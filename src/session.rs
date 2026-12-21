use crate::tool_session::{self, Owned, ToolRequest, ToolState, ToolStatus};
use crate::tools::{Timing, ToolLaunch};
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
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use std::{fs, mem, ptr, thread};
use windows_sys::Win32::Foundation::{
    ERROR_ACCESS_DENIED, ERROR_ALREADY_EXISTS, ERROR_DIRECTORY, ERROR_FILE_NOT_FOUND,
    ERROR_INVALID_PARAMETER, FILETIME, HANDLE, WAIT_OBJECT_0, WAIT_TIMEOUT,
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
    /// The complete save version kept after handoff and before any process started.
    /// Only a cheat launch asks for one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub restore_point: Option<saves::RestorePoint>,
    /// Tools requested with this launch and what happened to each so far.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tools: Vec<ToolStatus>,
}

/// The requested tool cannot be used, so the game was not started.
#[derive(Debug, Deserialize, Serialize)]
pub struct ToolBlocked {
    pub message: String,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum LaunchOutcome {
    Launched(LaunchReceipt),
    NeedsChoice(SavePrompt),
    ToolBlocked(ToolBlocked),
}

impl LaunchOutcome {
    pub fn into_receipt(self) -> Result<LaunchReceipt> {
        match self {
            Self::Launched(receipt) => Ok(receipt),
            Self::ToolBlocked(blocked) => bail!(
                "{}\n游戏未启动。可修复后重试、不使用金手指正常启动，或取消",
                blocked.message
            ),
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
    launch_with_tool(cli, directory, id, choice, None)
}

/// Launch through the session worker, which also opens `tool` at its timing.
pub fn launch_with_tool(
    cli: &Path,
    directory: &Path,
    id: i64,
    choice: &LaunchChoice,
    tool: Option<&ToolRequest>,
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
    if let Some(tool) = tool {
        fs::write(receipt.with_file_name("tool.json"), serde_json::to_vec(tool)?)?;
    }
    let worker = spawn_worker(cli, directory, &format!("track {id}"), &receipt)?;
    wait_for_receipt(&worker, &receipt)
}

/// Open a tool for a game that is already running, from its own worker. The worker
/// keeps the tool's copy until it exits and asks it to close when the game ends.
pub fn open_tool_while_running(
    cli: &Path,
    directory: &Path,
    id: i64,
    tool: &ToolRequest,
) -> Result<ToolStatus> {
    fs::create_dir_all(directory)?;
    let pending = tempfile::Builder::new()
        .prefix("tool-")
        .tempdir_in(directory)?;
    let receipt = pending.path().join("receipt.json");
    fs::write(receipt.with_file_name("tool.json"), serde_json::to_vec(tool)?)?;
    let worker = spawn_worker(cli, directory, &format!("track-tool {id}"), &receipt)?;
    wait_for_receipt(&worker, &receipt)
}

fn wait_for_receipt<T: serde::de::DeserializeOwned>(
    worker: &OwnedHandle,
    receipt: &Path,
) -> Result<T> {
    let mut exited = false;
    loop {
        match fs::read(receipt) {
            Ok(data) => {
                let result: Result<T, String> = serde_json::from_slice(&data)?;
                return result.map_err(anyhow::Error::msg);
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error.into()),
        }
        if exited {
            bail!("Session worker exited before confirming launch");
        }
        exited = process_exited(worker, 10)?;
    }
}

fn spawn_worker(cli: &Path, directory: &Path, action: &str, receipt: &Path) -> Result<OwnedHandle> {
    let wide = |value: &OsStr| value.encode_wide().chain([0]).collect::<Vec<u16>>();
    let exe = wide(cli.as_os_str());
    let cwd = wide(directory.as_os_str());
    // The worker records its own play session, so it gets its own log file.
    let log = crate::logging::path(directory, "cli");
    let level = crate::logging::configured_level(directory);
    let mut command = OsString::from(format!("game-launcher {action} \""));
    command.push(receipt);
    command.push("\" --log-file \"");
    command.push(log.as_os_str());
    command.push("\" --log-level ");
    command.push(level.label());
    log::info!(
        target: "session",
        "启动工作进程 action={action} receipt={} log={}",
        receipt.display(),
        log.display()
    );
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
        // Capture GetLastError before any filesystem probe overwrites the thread error state.
        let os_error = io::Error::last_os_error();
        return Err(format_worker_spawn_error(cli, directory, os_error));
    }
    // CreateProcessW transfers both handles to the caller on success.
    unsafe {
        let _thread = OwnedHandle::from_raw_handle(created.hThread);
        Ok(OwnedHandle::from_raw_handle(created.hProcess))
    }
}

fn read_request(receipt_file: &Path) -> Result<Option<ToolRequest>> {
    match fs::read(receipt_file.with_file_name("tool.json")) {
        Ok(data) => Ok(Some(serde_json::from_slice(&data)?)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error.into()),
    }
}

pub fn track(directory: &Path, id: i64, receipt_file: &Path) -> Result<()> {
    // Tools this session started. Whatever happens, each is kept until it exits.
    let mut owned = Vec::new();
    let started = read_request(receipt_file)
        .and_then(|request| begin(directory, id, receipt_file, request.as_ref(), &mut owned));
    let Started {
        mut library,
        lock,
        exit,
        elapsed_ms,
        session_id,
        game_pid,
        worker_event,
        details,
        receipt,
        mut delayed,
    } = match started {
        Ok(Some(started)) => started,
        Ok(None) => return Ok(()),
        Err(error) => {
            log::error!(target: "session", "启动失败 game={id} · {error:#}");
            let _ = send_receipt::<LaunchOutcome>(receipt_file, Err(format!("{error:#}")));
            // A tool opened before a game that failed to start belongs to this launch.
            tool_session::request_close(owned).settle(Library::open(directory).ok().as_ref());
            return Err(error);
        }
    };

    // Once the session is saved, even an exited caller must not prevent recording.
    let _ = send_receipt(receipt_file, Ok(LaunchOutcome::Launched(receipt)));
    log::info!(
        target: "session",
        "会话开始 game={id} session={session_id} game_pid={game_pid}"
    );
    let screenshots = crate::screenshots::listen(directory, id, game_pid);
    let mut next_checkpoint = Instant::now() + CHECKPOINT_INTERVAL;
    let exited = loop {
        let wake = delayed
            .as_ref()
            .map_or(next_checkpoint, |(at, _)| next_checkpoint.min(*at));
        match exit.recv_timeout(wake.saturating_duration_since(Instant::now())) {
            Ok(result) => break result,
            Err(RecvTimeoutError::Timeout) => {
                let now = Instant::now();
                if let Some((_, launch)) = delayed.take_if(|(at, _)| *at <= now) {
                    let (_, tool) =
                        tool_session::open(&library, id, Some(session_id), launch, false);
                    owned.extend(tool);
                }
                if now >= next_checkpoint {
                    next_checkpoint = now + CHECKPOINT_INTERVAL;
                    let checkpoint = unix_ms().and_then(|at| {
                        library.checkpoint_session(session_id, at, elapsed_ms()?)
                    });
                    if let Err(error) = checkpoint {
                        break Err(error);
                    }
                }
            }
            Err(error) => break Err(error.into()),
        }
    };
    // Stop accepting input now. Pending PNG writes can finish alongside save sync.
    if let Some(listener) = &screenshots {
        listener.stop();
    }
    let finished = exited.and_then(|(ended_unix_ms, duration_ms, exit_code)| {
        match library.finish_session(session_id, ended_unix_ms, duration_ms, exit_code) {
            Ok(()) => {
                log::info!(
                    target: "session",
                    "会话结束 game={id} session={session_id} exit_code={exit_code:?} duration_ms={duration_ms}"
                );
                Ok(())
            }
            Err(error) => Err(error),
        }
    });
    if let Err(error) = finished {
        // Whether the game is still running is unknown: leave its tools open, keep their copies.
        tool_session::hold(owned);
        return Err(error);
    }
    if let Some((_, launch)) = delayed {
        let _ = tool_session::cancel(&library, id, session_id, launch);
    }
    let closing = tool_session::request_close(owned);
    let saved = (|| {
        if details.installation.save_directory.is_some()
            && (library.drive_root()?.is_some()
                || details.save_sync.is_some() && !library.drive_confirmed()?)
        {
            let version = saves::save_after_play(&library, directory, id, &details)?;
            // Like the restore point link, history is best-effort: the save itself is done.
            let _ = library.record_session_saves(session_id, None, Some(&version.id));
        }
        Ok(())
    })();
    // The game is over: allow the next launch while its tools may still be open.
    drop((lock, worker_event));
    closing.settle(Some(&library));
    saved
}

/// Open a tool for an already running game, then stay until the tool exits.
pub fn track_tool(directory: &Path, id: i64, receipt_file: &Path) -> Result<()> {
    let opened = (|| {
        let library = Library::open(directory)?;
        let request = read_request(receipt_file)?.context("缺少工具请求")?;
        let (session_id, game) = library
            .running_game(id)?
            .context("游戏未在运行，请先启动游戏")?;
        let launch = tool_session::prepare(&library, &request)?;
        let (status, tool) = tool_session::open(&library, id, Some(session_id), launch, true);
        Ok::<_, anyhow::Error>((library, game, status, tool))
    })();
    let (library, game, status, tool) = match opened {
        Ok(opened) => opened,
        Err(error) => {
            let _ = send_receipt::<ToolStatus>(receipt_file, Err(format!("{error:#}")));
            return Err(error);
        }
    };
    let _ = send_receipt(receipt_file, Ok(status));
    let Some(tool) = tool else {
        return Ok(());
    };
    // Close the tool when the game ends. A game that cannot be watched is never assumed
    // to have ended, so its tool is only waited on and recorded once it exits.
    while !tool.exited(Duration::from_millis(500)) {
        if game.as_ref().is_some_and(|game| process_exited(game, 0).unwrap_or(true)) {
            break;
        }
    }
    tool_session::request_close(vec![tool]).settle(Some(&library));
    Ok(())
}

struct Started {
    library: Library,
    lock: fs::File,
    exit: mpsc::Receiver<Result<(u64, u64, Option<i32>)>>,
    elapsed_ms: Box<dyn Fn() -> Result<u64>>,
    session_id: i64,
    game_pid: u32,
    worker_event: OwnedHandle,
    details: GameDetails,
    receipt: LaunchReceipt,
    delayed: Option<(Instant, ToolLaunch)>,
}

fn blocked(receipt_file: &Path, message: String) -> Result<Option<Started>> {
    send_receipt(
        receipt_file,
        Ok(LaunchOutcome::ToolBlocked(ToolBlocked { message })),
    )?;
    Ok(None)
}

/// Everything up to a confirmed game start. Tools opened before the game are pushed
/// to `owned`, so the caller can ask them to close if the game does not start.
fn begin(
    directory: &Path,
    id: i64,
    receipt_file: &Path,
    request: Option<&ToolRequest>,
    owned: &mut Vec<Owned>,
) -> Result<Option<Started>> {
    let mut library = Library::open(directory)?;
    let lock = saves::lock_game(directory, id)?;
    let choice = match fs::read(receipt_file.with_file_name("choice.json")) {
        Ok(data) => serde_json::from_slice(&data)?,
        Err(error) if error.kind() == io::ErrorKind::NotFound => LaunchChoice::Automatic,
        Err(error) => return Err(error.into()),
    };
    library.ensure_game_idle(id)?;
    // Check the tool before touching saves, so a blocked tool leaves them as they were.
    let mut tool = match request.map(|request| tool_session::prepare(&library, request)) {
        None => None,
        Some(Ok(launch)) => Some(launch),
        Some(Err(error)) => return blocked(receipt_file, format!("{error:#}")),
    };
    let details = library.game_details(id)?;
    let (restored_path, notice) =
        match saves::prepare_for_launch(&library, directory, id, &details, choice)? {
            saves::PreparedSave::Ready { restored, notice } => (
                details
                    .installation
                    .save_directory
                    .clone()
                    .filter(|_| restored),
                notice,
            ),
            saves::PreparedSave::Choice(prompt) => {
                send_receipt(receipt_file, Ok(LaunchOutcome::NeedsChoice(prompt)))?;
                return Ok(None);
            }
        };
    // Keep the progress this launch begins with, before any tool or game starts.
    let restore_point = match request {
        None => None,
        Some(_) => match saves::capture_restore_point(&library, directory, id, &details) {
            Ok(point) => Some(point),
            Err(error) => {
                return blocked(receipt_file, format!("无法创建使用前恢复点 · {error:#}"));
            }
        },
    };
    let mut statuses = Vec::new();
    if let Some(launch) = tool.take_if(|launch| launch.timing == Timing::BeforeGame) {
        let (status, opened) = tool_session::open(&library, id, None, launch, false);
        if status.state == ToolState::Failed {
            return blocked(receipt_file, status.message.unwrap_or_default());
        }
        owned.extend(opened);
        statuses.push(status);
    }
    let StartedSession {
        mut game,
        mut receipt,
        started_ticks,
        worker_event,
        details,
    } = start_game(&mut library, id, restored_path.as_deref())?;
    // The game is running: from here on nothing may stop the session from being tracked.
    for tool in owned.iter() {
        let _ = tool.link(&library, receipt.session_id);
    }
    if let Some(saves::RestorePoint::Created { version, .. }) = &restore_point {
        let _ = library.record_session_saves(receipt.session_id, Some(&version.id), None);
    }
    // Sample the exit on its own thread, so a slow tool start or SQLite write cannot shift it.
    let elapsed_ms =
        move || -> Result<u64> { Ok(awake_ticks()?.saturating_sub(started_ticks) / 10_000) };
    let (finished, exit) = mpsc::channel();
    thread::Builder::new().spawn(move || {
        let result = (|| -> Result<_> {
            let status = game.wait()?;
            Ok((unix_ms()?, elapsed_ms()?, status.code()))
        })();
        let _ = finished.send(result);
    })?;
    let mut delayed = None;
    if let Some(launch) = tool {
        match launch.timing {
            Timing::Delay { seconds } => {
                statuses.push(ToolStatus::new(&launch, ToolState::Scheduled));
                delayed = Some((Instant::now() + Duration::from_secs(seconds.into()), launch));
            }
            Timing::Manual => {
                statuses.push(ToolStatus::new(&launch, ToolState::Manual));
                let _ = launch.discard();
            }
            Timing::AfterGame | Timing::BeforeGame => {
                let (status, opened) =
                    tool_session::open(&library, id, Some(receipt.session_id), launch, false);
                owned.extend(opened);
                statuses.push(status);
            }
        }
    }
    receipt.save_notice = notice;
    receipt.restore_point = restore_point;
    receipt.tools = statuses;
    Ok(Some(Started {
        library,
        lock,
        exit,
        elapsed_ms: Box::new(elapsed_ms),
        session_id: receipt.session_id,
        game_pid: receipt.game_pid,
        worker_event,
        details,
        receipt,
        delayed,
    }))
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
        .map_err(|os_error| {
            format_game_spawn_error(&installation.executable, working_directory, os_error)
        })?;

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
            restore_point: None,
            tools: Vec::new(),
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

/// A waitable handle to `pid`, only if it is still the process created at `created_at`.
pub(crate) fn open_process(pid: u32, created_at: u64) -> Result<Option<OwnedHandle>> {
    // SAFETY: OpenProcess has no pointer arguments; a non-null result is owned below.
    let process = unsafe {
        OpenProcess(
            PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE,
            0,
            pid,
        )
    };
    if process.is_null() {
        return Ok(None);
    }
    let process = unsafe { OwnedHandle::from_raw_handle(process) };
    if process_exited(&process, 0)? || process_creation_time(process.as_raw_handle())? != created_at
    {
        return Ok(None);
    }
    Ok(Some(process))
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

fn send_receipt<T: Serialize>(file: &Path, receipt: Result<T, String>) -> Result<()> {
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

fn is_missing_path_or_dir_error(error: &io::Error) -> bool {
    matches!(
        error.kind(),
        io::ErrorKind::NotFound | io::ErrorKind::NotADirectory
    ) || error.raw_os_error() == Some(ERROR_DIRECTORY as i32)
}

fn format_worker_spawn_error(cli: &Path, directory: &Path, os_error: io::Error) -> anyhow::Error {
    let context = if is_missing_path_or_dir_error(&os_error) {
        if !cli.is_file() {
            format!(
                "找不到启动器会话组件 {}（安装或打包可能不完整，并非游戏文件缺失）",
                cli.display()
            )
        } else if !directory.is_dir() {
            format!(
                "找不到会话工作目录 {}（无法启动会话组件 {}）",
                directory.display(),
                cli.display()
            )
        } else {
            format!(
                "无法启动会话工作进程 {}（工作目录：{}）",
                cli.display(),
                directory.display()
            )
        }
    } else {
        format!("无法启动会话工作进程 {}", cli.display())
    };
    anyhow::Error::new(os_error).context(context)
}

fn format_game_spawn_error(
    executable: &Path,
    working_directory: &Path,
    os_error: io::Error,
) -> anyhow::Error {
    let context = if is_missing_path_or_dir_error(&os_error) {
        if !executable.is_file() {
            format!("找不到游戏可执行文件 {}", executable.display())
        } else if !working_directory.is_dir() {
            format!(
                "找不到游戏工作目录 {}（游戏程序：{}）",
                working_directory.display(),
                executable.display()
            )
        } else {
            format!(
                "无法启动游戏程序 {}（工作目录：{}）",
                executable.display(),
                working_directory.display()
            )
        }
    } else {
        format!("无法启动游戏程序 {}", executable.display())
    };
    anyhow::Error::new(os_error).context(context)
}

fn awake_ticks() -> Result<u64> {
    let mut ticks = 0;
    // Windows writes the count of 100 ns ticks excluding sleep and hibernation.
    if unsafe { QueryUnbiasedInterruptTime(&mut ticks) } == 0 {
        return Err(io::Error::last_os_error().into());
    }
    Ok(ticks)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn worker_spawn_error_reports_missing_cli_component() {
        let dir = tempfile::tempdir().unwrap();
        let missing_cli = dir.path().join("game-launcher.exe");
        let error = format_worker_spawn_error(
            &missing_cli,
            dir.path(),
            io::Error::from_raw_os_error(ERROR_FILE_NOT_FOUND as i32),
        );
        let text = format!("{error:#}");
        assert!(text.contains("找不到启动器会话组件"), "{text}");
        assert!(text.contains("并非游戏文件缺失"), "{text}");
        assert!(text.contains(&missing_cli.display().to_string()), "{text}");
        assert!(text.contains("os error 2"), "{text}");
    }

    #[test]
    fn worker_spawn_error_reports_missing_directory_for_error_directory() {
        let dir = tempfile::tempdir().unwrap();
        let cli = dir.path().join("game-launcher.exe");
        fs::write(&cli, b"").unwrap();
        let missing_dir = dir.path().join("missing-cwd");
        let error = format_worker_spawn_error(
            &cli,
            &missing_dir,
            io::Error::from_raw_os_error(ERROR_DIRECTORY as i32),
        );
        let text = format!("{error:#}");
        assert!(text.contains("找不到会话工作目录"), "{text}");
        assert!(text.contains(&missing_dir.display().to_string()), "{text}");
        assert!(text.contains(&cli.display().to_string()), "{text}");
        assert!(text.contains("267"), "{text}");
    }

    #[test]
    fn game_spawn_error_distinguishes_missing_executable_and_directory() {
        let dir = tempfile::tempdir().unwrap();
        let missing_exe = dir.path().join("game.exe");
        let exe_error = format_game_spawn_error(
            &missing_exe,
            dir.path(),
            io::Error::from_raw_os_error(ERROR_FILE_NOT_FOUND as i32),
        );
        let exe_text = format!("{exe_error:#}");
        assert!(exe_text.contains("找不到游戏可执行文件"), "{exe_text}");
        assert!(exe_text.contains(&missing_exe.display().to_string()), "{exe_text}");

        let exe = std::env::current_exe().unwrap();
        let missing_dir = dir.path().join("missing-working-dir");
        let dir_error = format_game_spawn_error(
            &exe,
            &missing_dir,
            io::Error::from_raw_os_error(ERROR_DIRECTORY as i32),
        );
        let dir_text = format!("{dir_error:#}");
        assert!(dir_text.contains("找不到游戏工作目录"), "{dir_text}");
        assert!(dir_text.contains(&missing_dir.display().to_string()), "{dir_text}");
        assert!(dir_text.contains(&exe.display().to_string()), "{dir_text}");
        assert!(dir_text.contains("267"), "{dir_text}");
    }

    #[test]
    fn game_spawn_error_keeps_non_missing_errors_generic() {
        let dir = tempfile::tempdir().unwrap();
        let missing_exe = dir.path().join("game.exe");
        let error = format_game_spawn_error(
            &missing_exe,
            dir.path(),
            io::Error::new(io::ErrorKind::PermissionDenied, "denied"),
        );
        let text = format!("{error:#}");
        assert!(text.contains("无法启动游戏程序"), "{text}");
        assert!(!text.contains("找不到游戏可执行文件"), "{text}");
        assert!(text.contains("denied"), "{text}");
    }

    #[test]
    fn real_spawn_with_missing_working_directory_reports_missing_directory() {
        let dir = tempfile::tempdir().unwrap();
        let exe = std::env::current_exe().unwrap();
        let missing_dir = dir.path().join("no-such-workdir");
        let os_error = Command::new(&exe)
            .current_dir(&missing_dir)
            .spawn()
            .expect_err("spawn must fail when working directory does not exist");
        assert!(is_missing_path_or_dir_error(&os_error), "{os_error:?}");
        let text = format!("{:#}", format_game_spawn_error(&exe, &missing_dir, os_error));
        assert!(text.contains("找不到游戏工作目录"), "{text}");
        assert!(text.contains(&missing_dir.display().to_string()), "{text}");
    }

    #[test]
    fn launch_with_tool_reports_missing_worker_component() {
        let dir = tempfile::tempdir().unwrap();
        let missing_cli = dir.path().join("game-launcher.exe");
        let error = launch_with_tool(&missing_cli, dir.path(), 1, &LaunchChoice::Automatic, None)
            .expect_err("launch must fail when session worker executable is missing");
        let text = format!("{error:#}");
        assert!(text.contains("找不到启动器会话组件"), "{text}");
        assert!(text.contains(&missing_cli.display().to_string()), "{text}");
    }
}
