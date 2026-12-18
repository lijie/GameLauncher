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

fn ensure_parent(path: &Path) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    Ok(())
}

fn unpack(zip: &[u8], stage: &Path) -> Result<Vec<String>> {
    let files = entries(zip)?;
    let mut archive = zip::ZipArchive::new(Cursor::new(zip))?;
    for name in &files {
        let entry = archive.by_name(name)?;
        let path = stage.join(name);
        ensure_parent(&path)?;
        let mut output = fs::File::create_new(&path)?;
        let n = io::copy(&mut entry.take(LIMIT + 1), &mut output)?;
        ensure!(n <= LIMIT, "Invalid file size");
        output.sync_all()?;
    }
    Ok(files)
}

fn trial(root: &Path, stage: &Path) -> Result<()> {
    let mut child = Command::new(root.join(LAUNCHER))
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
    ensure_parent(to)?;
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

fn replace(root: &Path, stage: &Path, data: &Path, files: &[String]) -> Result<()> {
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
    for name in files {
        let path = root.join(name);
        if path.exists() {
            let saved = backup.join(name);
            ensure_parent(&saved)?;
            fs::copy(path, saved)?;
        }
    }
    fs::write(stage.join("replacing"), [])?;
    let mut installed = Vec::new();
    let result = (|| -> Result<()> {
        // Replace the desktop executable last, after all supporting files.
        let (shell, others): (Vec<&String>, Vec<&String>) = files
            .iter()
            .partition(|name| name.as_str() == LAUNCHER);
        for name in others.into_iter().chain(shell) {
            replace_file(&stage.join(name), &root.join(name))?;
            installed.push(name);
        }
        fs::write(stage.join("testing"), [])?;
        trial(root, stage)
    })();
    if let Err(error) = result {
        let ran = installed.len() == files.len();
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
    let files = unpack(&zip, stage)?;
    let lock = lock_file(data)?;
    for _ in 0..100 {
        if lock.try_lock().is_ok() {
            let result = replace(root, stage, data, &files);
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
            Command::new(root.join(LAUNCHER))
                .arg("--update-failed")
                .spawn()?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use zip::write::SimpleFileOptions;

    fn archive(entries: &[(&str, &[u8])]) -> Vec<u8> {
        let mut writer = zip::ZipWriter::new(Cursor::new(Vec::new()));
        for (name, data) in entries {
            writer
                .start_file(*name, SimpleFileOptions::default())
                .unwrap();
            writer.write_all(data).unwrap();
        }
        writer.finish().unwrap().into_inner()
    }

    #[test]
    fn unpack_creates_every_nested_file() {
        let stage = tempfile::tempdir().unwrap();
        let entries = [
            (LAUNCHER, b"shell".as_slice()),
            (CLI, b"cli"),
            (UPDATER, b"updater"),
            ("nsh/app.json", b"{}"),
            ("nsh/nested/bundle.nshc", b"bundle"),
            ("nsh/empty.txt", b""),
            ("extras/notes.txt", b"extra"),
        ];
        let bytes = archive(&entries);
        let files = unpack(&bytes, stage.path()).unwrap();
        assert_eq!(files.len(), entries.len());
        for (name, data) in entries {
            assert_eq!(fs::read(stage.path().join(name)).unwrap(), data, "{name}");
        }
    }

    #[test]
    fn unpack_rejects_archives_outside_the_launcher_folder() {
        let stage = tempfile::tempdir().unwrap();
        let entries = [
            (LAUNCHER, b"shell".as_slice()),
            (CLI, b"cli"),
            (UPDATER, b"updater"),
            ("../escape.txt", b"bad"),
        ];
        assert!(unpack(&archive(&entries), stage.path()).is_err());
        assert!(!stage.path().join("../escape.txt").exists());
    }

    #[test]
    fn unpack_rejects_an_archive_without_the_shell() {
        let stage = tempfile::tempdir().unwrap();
        let entries = [(CLI, b"cli".as_slice()), (UPDATER, b"updater")];
        let error = unpack(&archive(&entries), stage.path())
            .unwrap_err()
            .to_string();
        assert!(error.contains(LAUNCHER), "{error}");
    }

    #[test]
    fn replace_file_moves_into_a_new_shell_folder() {
        let temp = tempfile::tempdir().unwrap();
        let from = temp.path().join("app.json");
        fs::write(&from, b"new").unwrap();
        let to = temp.path().join("nsh").join("app.json");
        replace_file(&from, &to).unwrap();
        assert_eq!(fs::read(&to).unwrap(), b"new");
        assert!(!from.exists());
    }
}
