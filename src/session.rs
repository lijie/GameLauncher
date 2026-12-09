use crate::Library;
use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use std::ffi::{OsStr, OsString};
use std::io;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::path::Path;
use std::process::{self, Child, Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};
use std::{fs, mem, ptr};
use windows_sys::Win32::Foundation::{WAIT_OBJECT_0, WAIT_TIMEOUT};
use windows_sys::Win32::System::Threading::{
    CREATE_NO_WINDOW, CreateProcessW, PROCESS_INFORMATION, STARTUPINFOW, WaitForSingleObject,
};
use windows_sys::Win32::System::WindowsProgramming::QueryUnbiasedInterruptTime;

#[derive(Debug, Deserialize, Serialize)]
pub struct LaunchReceipt {
    pub session_id: i64,
    pub game_pid: u32,
    pub worker_pid: u32,
}

pub fn launch(cli: &Path, directory: &Path, id: i64) -> Result<LaunchReceipt> {
    fs::create_dir_all(directory)?;
    let pending = tempfile::Builder::new()
        .prefix("launch-")
        .tempdir_in(directory)?;
    let receipt = pending.path().join("receipt.json");
    let worker = spawn_worker(cli, directory, id, &receipt)?;
    let mut exited = false;
    loop {
        match fs::read(&receipt) {
            Ok(data) => {
                let result: Result<LaunchReceipt, String> = serde_json::from_slice(&data)?;
                return result.map_err(anyhow::Error::msg);
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error.into()),
        }
        if exited {
            bail!("Session worker exited before confirming launch");
        }
        // The owned handle remains valid until this function returns.
        match unsafe { WaitForSingleObject(worker.as_raw_handle(), 10) } {
            WAIT_OBJECT_0 => exited = true,
            WAIT_TIMEOUT => {}
            _ => return Err(io::Error::last_os_error().into()),
        }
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
        let (game, receipt, started_ticks) = start_game(&mut library, id)?;
        Ok::<_, anyhow::Error>((library, game, receipt, started_ticks))
    })();
    let (library, mut game, receipt, started_ticks) = match started {
        Ok(started) => started,
        Err(error) => {
            let _ = send_receipt(receipt_file, Err(format!("{error:#}")));
            return Err(error);
        }
    };

    let session_id = receipt.session_id;
    // Once the session is saved, even an exited caller must not prevent recording.
    let _ = send_receipt(receipt_file, Ok(receipt));
    let status = game.wait()?;
    let duration_ms = awake_ticks()?.saturating_sub(started_ticks) / 10_000;
    library.finish_session(session_id, unix_ms()?, duration_ms, status.code())
}

fn start_game(library: &mut Library, id: i64) -> Result<(Child, LaunchReceipt, u64)> {
    let pending = library.prepare_session(id)?;
    let installation = &pending.installation;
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
    let session_id = match pending.confirm(started_unix_ms, game_pid, worker_pid) {
        Ok(session_id) => session_id,
        Err(error) => {
            let _ = game.kill();
            let _ = game.wait();
            return Err(error.context("Could not save the new play session"));
        }
    };
    Ok((
        game,
        LaunchReceipt {
            session_id,
            game_pid,
            worker_pid,
        },
        started_ticks,
    ))
}

fn send_receipt(file: &Path, receipt: Result<LaunchReceipt, String>) -> Result<()> {
    let partial = file.with_extension("tmp");
    fs::write(&partial, serde_json::to_vec(&receipt)?)?;
    fs::rename(partial, file)?;
    Ok(())
}

fn unix_ms() -> Result<u64> {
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
