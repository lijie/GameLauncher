use crate::{GameDetails, LaunchChoice, Library, RestoreSelection, SavePrompt, saves};
use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};
use std::ffi::{OsStr, OsString};
use std::io;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::path::Path;
use std::process::{self, Child, Command, Stdio};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use std::{fs, mem, ptr, thread};
use windows_sys::Win32::Foundation::{
    ERROR_ACCESS_DENIED, ERROR_ALREADY_EXISTS, ERROR_FILE_NOT_FOUND, ERROR_INVALID_PARAMETER,
    FILETIME, HANDLE, WAIT_OBJECT_0, WAIT_TIMEOUT,
};
use windows_sys::Win32::System::Threading::{
    CREATE_NO_WINDOW, CreateEventW, CreateProcessW, GetProcessTimes, OpenEventW, OpenProcess,
    PROCESS_INFORMATION, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE, STARTUPINFOW,
    SYNCHRONIZATION_SYNCHRONIZE, WaitForSingleObject,
};
use windows_sys::Win32::System::WindowsProgramming::QueryUnbiasedInterruptTime;

const CHECKPOINT_INTERVAL: Duration = Duration::from_secs(5);

#[derive(Debug, Deserialize, Serialize)]
pub struct LaunchReceipt {
    pub session_id: i64,
    pub game_pid: u32,
    pub worker_pid: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub save_notice: Option<String>,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum LaunchOutcome {
    Launched(LaunchReceipt),
    NeedsChoice(SavePrompt),
}

impl LaunchOutcome {
    pub fn into_receipt(self) -> Result<LaunchReceipt> {
        match self {
            Self::Launched(receipt) => Ok(receipt),
            Self::NeedsChoice(prompt) => {
                let versions = prompt
                    .versions
                    .iter()
                    .map(|version| version.id.as_str())
                    .collect::<Vec<_>>();
                let mut actions = vec!["重新运行 launch 以检查"];
                if prompt.local_save {
                    actions.push("--local 继续本机存档");
                    if prompt.can_share {
                        actions.push("--share-local 发布本机进度");
                    }
                } else {
                    actions.push("--start-new 开始新进度");
                }
                if !versions.is_empty() {
                    actions.push("saves restore-launch 恢复指定版本");
                    if prompt.can_share {
                        actions.push("--share-version <版本 ID> 发布所选进度");
                    }
                }
                let seen_heads = prompt
                    .heads
                    .iter()
                    .map(|head| format!("--expect-head {head}"))
                    .collect::<Vec<_>>()
                    .join(" ");
                bail!(
                    "{}\n{}\n{}{}",
                    prompt.message,
                    actions.join("；"),
                    versions.join("\n"),
                    if prompt.can_share && !seen_heads.is_empty() {
                        format!("\n用以下参数确认发布基于这些可见进度：{seen_heads}")
                    } else {
                        String::new()
                    }
                );
            }
        }
    }
}

pub fn launch(cli: &Path, directory: &Path, id: i64) -> Result<LaunchReceipt> {
    launch_with_choice(cli, directory, id, &LaunchChoice::Automatic)?.into_receipt()
}

pub fn restore_and_launch(
    cli: &Path,
    directory: &Path,
    id: i64,
    selection: &RestoreSelection,
) -> Result<LaunchReceipt> {
    let selection = RestoreSelection {
        source: selection.source,
        version: selection.version.clone(),
    };
    launch_with_choice(cli, directory, id, &LaunchChoice::Restore(selection))?.into_receipt()
}

pub fn launch_with_choice(
    cli: &Path,
    directory: &Path,
    id: i64,
    choice: &LaunchChoice,
) -> Result<LaunchOutcome> {
    fs::create_dir_all(directory)?;
    let pending = tempfile::Builder::new()
        .prefix("launch-")
        .tempdir_in(directory)?;
    let receipt = pending.path().join("receipt.json");
    fs::write(
        receipt.with_file_name("choice.json"),
        serde_json::to_vec(choice)?,
    )?;
    let worker = spawn_worker(cli, directory, id, &receipt)?;
    let mut exited = false;
    loop {
        match fs::read(&receipt) {
            Ok(data) => {
                let result: Result<LaunchOutcome, String> = serde_json::from_slice(&data)?;
                return result.map_err(anyhow::Error::msg);
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error.into()),
        }
        if exited {
            bail!("Session worker exited before confirming launch");
        }
        exited = process_exited(&worker, 10)?;
    }
}

fn spawn_worker(cli: &Path, directory: &Path, id: i64, receipt: &Path) -> Result<OwnedHandle> {
    let wide = |value: &OsStr| value.encode_wide().chain([0]).collect::<Vec<u16>>();
    let exe = wide(cli.as_os_str());
    let cwd = wide(directory.as_os_str());
    let mut command = OsString::from(format!("game-launcher track {id} \""));
    command.push(receipt);
    command.push("\"");
    let mut command = wide(&command);
    let startup = STARTUPINFOW {
        cb: mem::size_of::<STARTUPINFOW>() as u32,
        ..Default::default()
    };
    let mut created = PROCESS_INFORMATION::default();
    // Prevent the worker (and game) from inheriting a redirected CLI output pipe.
    // The UTF-16 buffers and output struct live through the call.
    let success = unsafe {
        CreateProcessW(
            exe.as_ptr(),
            command.as_mut_ptr(),
            ptr::null(),
            ptr::null(),
            0,
            CREATE_NO_WINDOW,
            ptr::null(),
            cwd.as_ptr(),
            &startup,
            &mut created,
        )
    };
    if success == 0 {
        return Err(io::Error::last_os_error())
            .with_context(|| format!("Could not start the session worker at {}", cli.display()));
    }
    // CreateProcessW transfers both handles to the caller on success.
    unsafe {
        let _thread = OwnedHandle::from_raw_handle(created.hThread);
        Ok(OwnedHandle::from_raw_handle(created.hProcess))
    }
}

pub fn track(directory: &Path, id: i64, receipt_file: &Path) -> Result<()> {
    let started = (|| {
        let mut library = Library::open(directory)?;
        let lock = saves::lock_game(directory, id)?;
        let choice = match fs::read(receipt_file.with_file_name("choice.json")) {
            Ok(data) => serde_json::from_slice(&data)?,
            Err(error) if error.kind() == io::ErrorKind::NotFound => LaunchChoice::Automatic,
            Err(error) => return Err(error.into()),
        };
        library.ensure_game_idle(id)?;
        let details = library.game_details(id)?;
        let (restored_path, notice) =
            match saves::prepare_for_launch(&library, directory, id, &details, choice)? {
                saves::PreparedSave::Ready { restored, notice } => (
                    details.installation.save_directory.filter(|_| restored),
                    notice,
                ),
                saves::PreparedSave::Choice(prompt) => {
                    send_receipt(receipt_file, Ok(LaunchOutcome::NeedsChoice(prompt)))?;
                    return Ok(None);
                }
            };
        let mut session = start_game(&mut library, id, restored_path.as_deref())?;
        session.receipt.save_notice = notice;
        Ok::<_, anyhow::Error>(Some((library, session, lock)))
    })();
    let (library, session, _lock) = match started {
        Ok(Some(started)) => started,
        Ok(None) => return Ok(()),
        Err(error) => {
            let _ = send_receipt(receipt_file, Err(format!("{error:#}")));
            return Err(error);
        }
    };
    let StartedSession {
        mut game,
        receipt,
        started_ticks,
        worker_event: _worker_event,
        details,
    } = session;

    let session_id = receipt.session_id;
    let game_pid = receipt.game_pid;
    // Once the session is saved, even an exited caller must not prevent recording.
    let _ = send_receipt(receipt_file, Ok(LaunchOutcome::Launched(receipt)));
    // Sample the exit independently of any SQLite checkpoint or disk flush.
    let (finished, exit) = mpsc::channel();
    let elapsed_ms =
        move || -> Result<u64> { Ok(awake_ticks()?.saturating_sub(started_ticks) / 10_000) };
    thread::Builder::new().spawn(move || {
        let result = (|| -> Result<_> {
            let status = game.wait()?;
            Ok((unix_ms()?, elapsed_ms()?, status.code()))
        })();
        let _ = finished.send(result);
    })?;
    let screenshots = crate::screenshots::listen(directory, id, game_pid);
    loop {
        match exit.recv_timeout(CHECKPOINT_INTERVAL) {
            Ok(result) => {
                // Stop accepting input now. Pending PNG writes can finish alongside save sync.
                if let Some(listener) = &screenshots {
                    listener.stop();
                }
                let (ended_unix_ms, duration_ms, exit_code) = result?;
                library.finish_session(session_id, ended_unix_ms, duration_ms, exit_code)?;
                if details.installation.save_directory.is_some()
                    && (library.drive_root()?.is_some()
                        || details.save_sync.is_some() && !library.drive_confirmed()?)
                {
                    saves::save_after_play(&library, directory, id, &details)?;
                }
                return Ok(());
            }
            Err(RecvTimeoutError::Timeout) => {
                library.checkpoint_session(session_id, unix_ms()?, elapsed_ms()?)?;
            }
            Err(error) => return Err(error.into()),
        }
    }
}

struct StartedSession {
    game: Child,
    receipt: LaunchReceipt,
    started_ticks: u64,
    worker_event: OwnedHandle,
    details: GameDetails,
}

fn start_game(
    library: &mut Library,
    id: i64,
    restored_path: Option<&Path>,
) -> Result<StartedSession> {
    let pending = library.prepare_session(id)?;
    let worker_event = create_worker_event(&pending.worker_token)?;
    let installation = &pending.details.installation;
    if let Some(path) = restored_path {
        ensure!(
            installation.save_directory.as_deref() == Some(path),
            "本机存档位置已改变，请确认配置后重试"
        );
    }
    let working_directory = installation
        .working_directory
        .as_deref()
        .or_else(|| installation.executable.parent())
        .context("Game executable has no parent directory")?;
    let started_unix_ms = unix_ms()?;
    let started_ticks = awake_ticks()?;
    let mut game = Command::new(&installation.executable)
        .args(&installation.args)
        .current_dir(working_directory)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .with_context(|| format!("Could not start {}", installation.executable.display()))?;

    let worker_pid = process::id();
    let game_pid = game.id();
    let confirmed = process_creation_time(game.as_raw_handle())
        .and_then(|created_at| pending.confirm(started_unix_ms, game_pid, worker_pid, created_at));
    let (session_id, details) = match confirmed {
        Ok(session) => session,
        Err(error) => {
            let _ = game.kill();
            let _ = game.wait();
            return Err(error.context("Could not save the new play session"));
        }
    };
    Ok(StartedSession {
        game,
        receipt: LaunchReceipt {
            session_id,
            game_pid,
            worker_pid,
            save_notice: None,
        },
        started_ticks,
        worker_event,
        details,
    })
}

fn process_exited(process: &impl AsRawHandle, timeout_ms: u32) -> io::Result<bool> {
    match unsafe { WaitForSingleObject(process.as_raw_handle(), timeout_ms) } {
        WAIT_OBJECT_0 => Ok(true),
        WAIT_TIMEOUT => Ok(false),
        _ => Err(io::Error::last_os_error()),
    }
}

fn worker_event_name(token: &str) -> Vec<u16> {
    format!("Global\\GameLauncherWorker-{token}")
        .encode_utf16()
        .chain([0])
        .collect()
}

fn create_worker_event(token: &str) -> Result<OwnedHandle> {
    let name = worker_event_name(token);
    let event = unsafe { CreateEventW(ptr::null(), 0, 0, name.as_ptr()) };
    let error = io::Error::last_os_error();
    if event.is_null() {
        return Err(error.into());
    }
    let event = unsafe { OwnedHandle::from_raw_handle(event) };
    if error.raw_os_error() == Some(ERROR_ALREADY_EXISTS as i32) {
        bail!("Play session worker event already exists");
    }
    Ok(event)
}

pub(crate) fn worker_event_exists(token: &str) -> Result<bool> {
    let name = worker_event_name(token);
    // Windows closes the worker's event handle when the worker exits or the system restarts.
    let event = unsafe { OpenEventW(SYNCHRONIZATION_SYNCHRONIZE, 0, name.as_ptr()) };
    if !event.is_null() {
        drop(unsafe { OwnedHandle::from_raw_handle(event) });
        return Ok(true);
    }
    let error = io::Error::last_os_error();
    match error.raw_os_error().map(|code| code as u32) {
        Some(ERROR_FILE_NOT_FOUND) => Ok(false),
        Some(ERROR_ACCESS_DENIED) => Ok(true),
        _ => Err(error.into()),
    }
}

pub(crate) enum ProcessCreation {
    Exact(u64),
    NoLaterThanUnixMs(u64),
}

pub(crate) fn process_is_running(pid: u32, expected: ProcessCreation) -> Result<bool> {
    let process = unsafe {
        OpenProcess(
            PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE,
            0,
            pid,
        )
    };
    if process.is_null() {
        let error = io::Error::last_os_error();
        return match error.raw_os_error().map(|code| code as u32) {
            Some(ERROR_INVALID_PARAMETER) => Ok(false),
            // Keep a PID-only legacy worker active when its identity cannot be checked.
            Some(ERROR_ACCESS_DENIED) => {
                Ok(matches!(expected, ProcessCreation::NoLaterThanUnixMs(_)))
            }
            _ => Err(error.into()),
        };
    }
    let process = unsafe { OwnedHandle::from_raw_handle(process) };
    if process_exited(&process, 0)? {
        return Ok(false);
    }
    let created_at = process_creation_time(process.as_raw_handle())?;
    Ok(match expected {
        ProcessCreation::Exact(expected) => created_at == expected,
        // Legacy workers only recorded the PID. Rule out processes created after the session.
        ProcessCreation::NoLaterThanUnixMs(started_unix_ms) => {
            const FILETIME_UNIX_OFFSET_MS: u64 = 11_644_473_600_000;
            created_at / 10_000 <= started_unix_ms + FILETIME_UNIX_OFFSET_MS
        }
    })
}

fn process_creation_time(process: HANDLE) -> Result<u64> {
    let mut created = FILETIME::default();
    let mut exited = FILETIME::default();
    let mut kernel = FILETIME::default();
    let mut user = FILETIME::default();
    if unsafe { GetProcessTimes(process, &mut created, &mut exited, &mut kernel, &mut user) } == 0 {
        return Err(io::Error::last_os_error().into());
    }
    Ok((u64::from(created.dwHighDateTime) << 32) | u64::from(created.dwLowDateTime))
}

fn send_receipt(file: &Path, receipt: Result<LaunchOutcome, String>) -> Result<()> {
    let partial = file.with_extension("tmp");
    fs::write(&partial, serde_json::to_vec(&receipt)?)?;
    fs::rename(partial, file)?;
    Ok(())
}

pub(crate) fn unix_ms() -> Result<u64> {
    Ok(SystemTime::now()
        .duration_since(UNIX_EPOCH)?
        .as_millis()
        .try_into()?)
}

fn awake_ticks() -> Result<u64> {
    let mut ticks = 0;
    // Windows writes the count of 100 ns ticks excluding sleep and hibernation.
    if unsafe { QueryUnbiasedInterruptTime(&mut ticks) } == 0 {
        return Err(io::Error::last_os_error().into());
    }
    Ok(ticks)
}
