#![windows_subsystem = "windows"]

use anyhow::{Context, Result, ensure};
use game_launcher::{data_dir, update::*};
use std::{
    env, fs,
    io::{self, Cursor, Read},
    path::Path,
    process::Command,
    thread::sleep,
    time::Duration,
};

fn unpack(zip: &[u8], stage: &Path) -> Result<()> {
    let mut archive = zip::ZipArchive::new(Cursor::new(zip))?;
    ensure!(archive.len() == FILES.len(), "Unexpected archive layout");
    for name in FILES {
        let entry = archive.by_name(name)?;
        let mut output = fs::File::create_new(stage.join(name))?;
        let n = io::copy(&mut entry.take(LIMIT + 1), &mut output)?;
        ensure!(n > 0 && n <= LIMIT, "Invalid file size");
        output.sync_all()?;
    }
    Ok(())
}

fn trial(root: &Path, stage: &Path) -> Result<()> {
    let mut child = Command::new(root.join(FILES[0]))
        .arg("--update-trial")
        .arg(stage)
        .spawn()?;
    for _ in 0..600 {
        if stage.join("ready").is_file() {
            if fs::write(stage.join("commit"), b"ok").is_ok() {
                return Ok(());
            }
            break;
        }
        match child.try_wait() {
            Ok(None) => sleep(Duration::from_millis(100)),
            Ok(Some(status)) => anyhow::bail!("Startup failed {status}"),
            Err(_) => break,
        }
    }
    let _ = child.kill();
    child.wait()?;
    anyhow::bail!("Startup timed out")
}

fn replace_file(from: &Path, to: &Path) -> Result<()> {
    for attempt in 0..50 {
        match fs::rename(from, to) {
            Ok(()) => return Ok(()),
            Err(e) if attempt < 49 && matches!(e.raw_os_error(), Some(5 | 32 | 33)) => {
                sleep(Duration::from_millis(100))
            }
            Err(e) => return Err(e).with_context(|| format!("Cannot replace {to:?}")),
        }
    }
    unreachable!()
}

fn replace(root: &Path, stage: &Path, data: &Path) -> Result<()> {
    let backup = stage.join("previous");
    fs::create_dir(&backup)?;
    let db = data.join("library.sqlite3");
    // Keep the snapshot on the database volume, even for a removable installation.
    let recovery = data.join(stage.file_name().context("Missing update id")?);
    fs::create_dir(&recovery)?;
    let snapshot = recovery.join("snapshot.sqlite3");
    // Include committed WAL pages even after an unclean desktop exit.
    rusqlite::Connection::open(&db)?.execute(
        "VACUUM INTO ?1",
        [snapshot.to_str().context("Invalid database path")?],
    )?;
    for name in FILES {
        let path = root.join(name);
        if path.exists() {
            fs::copy(path, backup.join(name))?;
        }
    }
    fs::write(stage.join("replacing"), [])?;
    let mut installed = Vec::new();
    let result = (|| -> Result<()> {
        // Replace the desktop executable last, after all supporting files.
        for name in FILES.into_iter().rev() {
            replace_file(&stage.join(name), &root.join(name))?;
            installed.push(name);
        }
        fs::write(stage.join("testing"), [])?;
        trial(root, stage)
    })();
    if let Err(error) = result {
        let ran = installed.len() == FILES.len();
        let mut failures = vec![];
        for name in installed.into_iter().rev() {
            let prev = backup.join(name);
            let dest = root.join(name);
            if let Err(e) = if prev.exists() {
                fs::rename(prev, dest)
            } else {
                fs::remove_file(dest)
            } {
                failures.push(e);
            }
        }
        if ran {
            for suffix in ["-wal", "-shm", "-journal", ""] {
                let file = format!("library.sqlite3{suffix}");
                let path = data.join(&file);
                if path.exists() {
                    fs::rename(path, recovery.join(file))?;
                }
            }
            replace_file(&snapshot, &db)?;
        }
        ensure!(failures.is_empty(), "Rollback incomplete {failures:?}");
        fs::write(stage.join("restored"), [])?;
        return Err(error);
    }
    let _ = fs::remove_file(snapshot);
    let _ = fs::remove_dir(recovery);
    Ok(())
}

fn run(root: &Path, stage: &Path, data: &Path) -> Result<()> {
    let manifest: Manifest = serde_json::from_slice(&fs::read(stage.join("latest.json"))?)?;
    let zip = fs::read(stage.join("download.zip"))?;
    manifest.verify(&zip)?;
    unpack(&zip, stage)?;
    let lock = lock_file(data)?;
    for _ in 0..100 {
        if lock.try_lock().is_ok() {
            let result = replace(root, stage, data);
            if result.is_err() && stage.join("testing").exists() && stage.join("restored").exists()
            {
                fs::write(data.join("update-blocked"), manifest.version)?;
            }
            return result;
        }
        sleep(Duration::from_millis(100));
    }
    anyhow::bail!("Launcher is busy")
}

fn main() -> Result<()> {
    let root = std::path::absolute(env::args_os().nth(1).context("Missing launcher path")?)?;
    let exe = env::current_exe()?;
    let stage = exe.parent().unwrap();
    ensure!(
        stage.parent() == Some(root.as_path())
            && stage
                .file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with(".launcher-update-"),
        "Invalid staging directory"
    );
    let data = data_dir()?;
    let _ = game_launcher::logging::install(
        &game_launcher::logging::path(&data, "updater"),
        game_launcher::logging::configured_level(&data),
    );
    log::info!(
        target: "updater",
        "启动 root={} stage={} data={}",
        root.display(),
        stage.display(),
        data.display()
    );
    if let Err(e) = run(&root, stage, &data) {
        log::error!(target: "updater", "更新失败 · {e:#}");
        fs::write(data.join("update-error.log"), format!("{e:#}\n{stage:?}"))?;
        if !stage.join("replacing").exists() || stage.join("restored").exists() {
            Command::new(root.join(FILES[0]))
                .arg("--update-failed")
                .spawn()?;
        }
    }
    Ok(())
}
