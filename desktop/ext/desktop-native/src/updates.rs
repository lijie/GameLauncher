//! Self-update command layer ported from `desktop/src/updates.rs`.
//!
//! Reuses `game_launcher::update` and `game-launcher-updater.exe`: the ECDSA
//! signature, portable ZIP, trial/commit handshake and rollback protocol are
//! unchanged.

use crate::types::UpdateStart;
use anyhow::{Context, Result, ensure};
use game_launcher::update::*;
use std::{
    ffi::{OsStr, OsString},
    fs,
    path::{Path, PathBuf},
    sync::{
        Mutex,
        atomic::{AtomicU64, Ordering},
    },
    time::Duration,
};

#[cfg(test)]
const CLEANUP_DELAY: Duration = Duration::from_millis(50);
#[cfg(not(test))]
const CLEANUP_DELAY: Duration = Duration::from_secs(3);

/// Opens the launcher lock or takes the updater's trial path.
///
/// The updater restarts the new shell with `--update-trial <stage>` and waits
/// for `start` to write `ready` before it commits by creating `commit`.
pub struct Updates {
    guard: Mutex<Option<fs::File>>,
    trial: Option<PathBuf>,
    pending: Mutex<Option<tempfile::TempDir>>,
    progress: AtomicU64,
    enabled: bool,
    failed: bool,
}

/// The outcome of asking to install a prepared update.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Installed {
    /// Another launcher or a game session holds the lock; the UI waits and retries.
    Busy,
    /// The updater worker started; the app must quit so it can replace the files.
    Started,
}

impl Updates {
    /// Opens the launcher lock, or enters the trial handshake when the updater restarted us.
    pub fn open(data: &Path) -> Result<Self> {
        let args: Vec<OsString> = std::env::args_os().skip(1).collect();
        let exe = std::env::current_exe()?;
        Self::open_with(data, KEY.is_some(), &args, &exe)
    }

    fn open_with(
        data: &Path,
        enabled: bool,
        args: &[OsString],
        exe: &Path,
    ) -> Result<Self> {
        let first = args.first().map(OsString::as_os_str);
        let trial = if enabled && first == Some(OsStr::new("--update-trial")) {
            let dir = PathBuf::from(args.get(1).context("No trial directory")?);
            ensure!(
                dir.parent() == exe.parent()
                    && dir
                        .file_name()
                        .is_some_and(|name| name.to_string_lossy().starts_with(".launcher-update-"))
                    && data
                        .join(dir.file_name().unwrap())
                        .join("snapshot.sqlite3")
                        .is_file()
                    && dir.join("testing").is_file()
                    && dir.join("previous").is_dir()
                    && !dir.join("commit").exists(),
                "Invalid trial"
            );
            Some(dir)
        } else {
            None
        };
        let guard = if trial.is_none() {
            Some(usage(data)?)
        } else {
            None
        };
        Ok(Self {
            guard: Mutex::new(guard),
            trial,
            pending: Mutex::new(None),
            progress: AtomicU64::new(0),
            enabled,
            failed: first == Some(OsStr::new("--update-failed")),
        })
    }

    /// Reports the launch state and completes the trial handshake.
    pub fn start(&self, data: &Path) -> Result<UpdateStart, String> {
        let mut guard = self.guard.lock().map_err(|error| error.to_string())?;
        let mut message = "";
        if guard.is_none() {
            let dir = self.trial.as_ref().ok_or("Invalid trial")?;
            fs::write(dir.join("ready"), []).map_err(|error| error.to_string())?;
            for _ in 0..300 {
                if dir.join("commit").is_file() {
                    if let Ok(file) = usage(data) {
                        *guard = Some(file);
                        message = "updated";
                        break;
                    }
                }
                std::thread::sleep(Duration::from_millis(50));
            }
            if guard.is_none() {
                return Err("更新未确认".into());
            }
            let stage = dir.clone();
            std::thread::spawn(move || {
                std::thread::sleep(CLEANUP_DELAY);
                cleanup(&stage);
            });
        } else if self.failed {
            message = "failed";
        }
        Ok(UpdateStart {
            version: CURRENT.to_owned(),
            enabled: self.enabled,
            result: message.to_owned(),
        })
    }

    /// Download progress in percent (0 when unknown).
    pub fn progress(&self) -> u64 {
        self.progress.load(Ordering::Relaxed)
    }

    /// Checks for an update: downloads and verifies it, returning the newer version or `None`.
    pub async fn check_update(&self, data: &Path) -> Result<Option<String>, String> {
        match download(self, data).await {
            Ok(next) => Ok(next),
            Err(error) => {
                let text = format!("{error:#}");
                crate::logs::warn("updates", &format!("检查更新失败 · {text}"));
                let _ = fs::write(data.join("update-check.log"), &text);
                Err(error.to_string())
            }
        }
    }

    /// Starts the updater worker for a prepared update.
    pub fn install(&self, data: &Path) -> Result<Installed, String> {
        let mut pending = self.pending.lock().map_err(|error| error.to_string())?;
        crate::logs::info("updates", "安装更新");
        let stage = pending.as_ref().ok_or("没有待安装的更新")?;
        let mut guard = self.guard.lock().map_err(|error| error.to_string())?;
        let file = guard.as_mut().ok_or("正在更新")?;
        file.unlock().map_err(|error| error.to_string())?;
        if file.try_lock().is_err() {
            file.lock_shared().map_err(|error| error.to_string())?;
            return Ok(Installed::Busy);
        }
        let root = stage.path().parent().ok_or("没有待安装的更新")?;
        if let Err(error) = std::process::Command::new(stage.path().join("worker.exe"))
            .arg(root)
            .env("GAME_LAUNCHER_DATA_DIR", data)
            .spawn()
        {
            crate::logs::error("updates", &format!("无法启动更新程序 · {error}"));
            let _ = file.unlock();
            let _ = file.lock_shared();
            return Err(error.to_string());
        }
        let _ = pending.take().unwrap().keep();
        Ok(Installed::Started)
    }
}

async fn read(
    client: &reqwest::Client,
    url: &str,
    limit: u64,
    progress: Option<&AtomicU64>,
) -> Result<Vec<u8>> {
    let mut response = client.get(url).send().await?.error_for_status()?;
    let total = response.content_length().unwrap_or(limit);
    ensure!(total <= limit, "Download too large");
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await? {
        ensure!(
            bytes.len() + chunk.len() <= limit as usize,
            "Download too large"
        );
        bytes.extend_from_slice(&chunk);
        if let Some(progress) = progress {
            progress.store(
                (100 * bytes.len() as u64 / total.max(1)).min(99),
                Ordering::Relaxed,
            );
        }
    }
    Ok(bytes)
}

async fn download(updates: &Updates, data: &Path) -> Result<Option<String>> {
    ensure!(updates.enabled, "Updates disabled");
    crate::logs::info("updates", "检查更新");
    updates.progress.store(0, Ordering::Relaxed);
    let client = reqwest::Client::builder()
        .https_only(true)
        .connect_timeout(Duration::from_secs(6))
        .timeout(Duration::from_secs(120))
        .build()?;
    let raw = read(
        &client,
        &format!("{REPO}/latest/download/latest.json"),
        16384,
        None,
    )
    .await?;
    let manifest: Manifest = serde_json::from_slice(&raw)?;
    if !manifest.newer()? {
        return Ok(None);
    }
    ensure!(
        fs::read_to_string(data.join("update-blocked"))
            .ok()
            .as_ref()
            != Some(&manifest.version),
        "已暂停安装该版本"
    );
    let exe = std::env::current_exe()?;
    let dir = exe.parent().context("No launcher folder")?;
    let stage = tempfile::Builder::new()
        .prefix(".launcher-update-")
        .tempdir_in(dir)?;
    let bytes = read(&client, &manifest.url(), LIMIT, Some(&updates.progress)).await?;
    manifest.verify(&bytes)?;
    fs::write(stage.path().join("latest.json"), raw)?;
    fs::write(stage.path().join("download.zip"), bytes)?;
    fs::copy(dir.join(UPDATER), stage.path().join("worker.exe"))?;
    crate::logs::info("updates", &format!("更新已就绪 version={}", manifest.version));
    *updates
        .pending
        .lock()
        .map_err(|error| anyhow::anyhow!(error.to_string()))? = Some(stage);
    Ok(Some(manifest.version))
}

/// Opens the release page in the browser.
pub fn release_page() -> Result<(), String> {
    std::process::Command::new("explorer.exe")
        .arg(REPO)
        .spawn()
        .map(|_| ())
        .map_err(|error| error.to_string())
}

/// Removes what the updater staged once the new version has committed.
fn cleanup(stage: &Path) {
    let previous = stage.join("previous");
    for name in FILES {
        let _ = fs::remove_file(previous.join(name));
    }
    let _ = fs::remove_dir_all(&previous);
    for name in [
        "restored",
        "latest.json",
        "download.zip",
        "worker.exe",
        "ready",
        "commit",
        "testing",
        "replacing",
    ] {
        let _ = fs::remove_file(stage.join(name));
    }
    let _ = fs::remove_dir_all(stage);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn launcher_exe(root: &Path) -> PathBuf {
        root.join("game-launcher-nsh.exe")
    }

    fn args(items: &[&str]) -> Vec<OsString> {
        items.iter().map(OsString::from).collect()
    }

    fn trial_args(dir: &Path) -> Vec<OsString> {
        vec![
            OsString::from("--update-trial"),
            dir.as_os_str().to_owned(),
        ]
    }

    fn stage(root: &Path, data: &Path) -> PathBuf {
        let dir = root.join(".launcher-update-test");
        fs::create_dir_all(dir.join("previous")).unwrap();
        fs::write(dir.join("testing"), []).unwrap();
        let recovery = data.join(dir.file_name().unwrap());
        fs::create_dir_all(&recovery).unwrap();
        fs::write(recovery.join("snapshot.sqlite3"), []).unwrap();
        dir
    }

    #[test]
    fn launch_reports_the_version_enabled_state_and_previous_result() {
        let temp = tempfile::tempdir().unwrap();
        let data = temp.path().join("data");
        let exe = launcher_exe(temp.path());

        let updates = Updates::open_with(&data, true, &args(&[]), &exe).unwrap();
        let start = updates.start(&data).unwrap();
        assert_eq!(start.version, CURRENT);
        assert!(start.enabled);
        assert_eq!(start.result, "");
        drop(updates);

        let updates = Updates::open_with(&data, true, &args(&["--update-failed"]), &exe).unwrap();
        assert_eq!(updates.start(&data).unwrap().result, "failed");
        drop(updates);

        let updates = Updates::open_with(&data, false, &args(&[]), &exe).unwrap();
        let start = updates.start(&data).unwrap();
        assert!(!start.enabled);
        assert_eq!(start.result, "");
    }

    #[test]
    fn another_launcher_prevents_opening() {
        let temp = tempfile::tempdir().unwrap();
        let data = temp.path().join("data");
        let exe = launcher_exe(temp.path());
        let writer = lock_file(&data).unwrap();
        writer.try_lock().unwrap();
        assert!(Updates::open_with(&data, true, &args(&[]), &exe).is_err());
        drop(writer);
        Updates::open_with(&data, true, &args(&[]), &exe).unwrap();
    }

    #[test]
    fn a_valid_trial_completes_when_the_updater_commits() {
        let temp = tempfile::tempdir().unwrap();
        let data = temp.path().join("data");
        let exe = launcher_exe(temp.path());
        let trial = stage(temp.path(), &data);
        let updates = Updates::open_with(&data, true, &trial_args(&trial), &exe).unwrap();
        fs::write(trial.join("commit"), b"ok").unwrap();
        let start = updates.start(&data).unwrap();
        assert_eq!(start.result, "updated");
        assert!(trial.join("ready").is_file());
        drop(updates);
    }


    #[test]
    fn invalid_trial_directories_are_rejected() {
        let cases: Vec<(&str, Box<dyn Fn(&Path, &Path)>)> = vec![
            (
                "missing testing marker",
                Box::new(|trial, _| fs::remove_file(trial.join("testing")).unwrap()),
            ),
            (
                "missing previous folder",
                Box::new(|trial, _| fs::remove_dir(trial.join("previous")).unwrap()),
            ),
            (
                "previous is a file",
                Box::new(|trial, _| {
                    fs::remove_dir(trial.join("previous")).unwrap();
                    fs::write(trial.join("previous"), []).unwrap();
                }),
            ),
            (
                "missing database snapshot",
                Box::new(|_, data| {
                    fs::remove_dir_all(data.join(".launcher-update-test")).unwrap();
                }),
            ),
            (
                "already committed",
                Box::new(|trial, _| fs::write(trial.join("commit"), []).unwrap()),
            ),
        ];
        for (label, mutate) in cases {
            let temp = tempfile::tempdir().unwrap();
            let data = temp.path().join("data");
            let exe = launcher_exe(temp.path());
            let trial = stage(temp.path(), &data);
            mutate(&trial, &data);
            let result = Updates::open_with(&data, true, &trial_args(&trial), &exe);
            assert!(result.is_err(), "{label}");
        }

        // A stage folder outside the executable's folder or without the updater's prefix is rejected.
        let temp = tempfile::tempdir().unwrap();
        let data = temp.path().join("data");
        let exe = launcher_exe(temp.path());
        let nested = temp.path().join("sub");
        let trial = stage(&nested, &data);
        assert!(Updates::open_with(&data, true, &trial_args(&trial), &exe).is_err());

        let temp = tempfile::tempdir().unwrap();
        let data = temp.path().join("data");
        let exe = launcher_exe(temp.path());
        let wrong_name = temp.path().join(".update-wrong");
        fs::create_dir_all(wrong_name.join("previous")).unwrap();
        fs::write(wrong_name.join("testing"), []).unwrap();
        let recovery = data.join(".update-wrong");
        fs::create_dir_all(&recovery).unwrap();
        fs::write(recovery.join("snapshot.sqlite3"), []).unwrap();
        assert!(
            Updates::open_with(&data, true, &trial_args(&wrong_name), &exe).is_err()
        );

        let temp = tempfile::tempdir().unwrap();
        let data = temp.path().join("data");
        let exe = launcher_exe(temp.path());
        assert!(
            Updates::open_with(&data, true, &args(&["--update-trial"]), &exe).is_err()
        );
    }

    #[test]
    fn a_committed_trial_removes_its_staging_files_after_start() {
        let temp = tempfile::tempdir().unwrap();
        let data = temp.path().join("data");
        let exe = launcher_exe(temp.path());
        let trial = stage(temp.path(), &data);
        fs::create_dir_all(trial.join("nsh")).unwrap();
        fs::write(trial.join("nsh").join("bundle.nshc"), []).unwrap();
        fs::create_dir_all(trial.join("previous").join("nsh")).unwrap();
        fs::write(trial.join("previous").join("nsh").join("app.json"), []).unwrap();
        for name in [
            "latest.json",
            "download.zip",
            "worker.exe",
            "replacing",
        ] {
            fs::write(trial.join(name), []).unwrap();
        }
        let updates = Updates::open_with(&data, true, &trial_args(&trial), &exe).unwrap();
        fs::write(trial.join("commit"), b"ok").unwrap();
        assert_eq!(updates.start(&data).unwrap().result, "updated");
        drop(updates);

        let deadline = std::time::Instant::now() + Duration::from_secs(3);
        while trial.exists() && std::time::Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(!trial.exists(), "staging folder was not cleaned up");
        assert!(temp.path().is_dir(), "the launcher folder must stay");
    }


    #[test]
    fn update_progress_starts_at_zero() {
        let temp = tempfile::tempdir().unwrap();
        let data = temp.path().join("data");
        let exe = launcher_exe(temp.path());
        let updates = Updates::open_with(&data, true, &args(&[]), &exe).unwrap();
        assert_eq!(updates.progress(), 0);
    }

    #[test]
    fn install_requires_a_prepared_update() {
        let temp = tempfile::tempdir().unwrap();
        let data = temp.path().join("data");
        let exe = launcher_exe(temp.path());
        let updates = Updates::open_with(&data, true, &args(&[]), &exe).unwrap();
        assert_eq!(updates.install(&data).unwrap_err(), "没有待安装的更新");
    }

    #[test]
    fn install_is_refused_while_the_trial_is_unconfirmed() {
        let temp = tempfile::tempdir().unwrap();
        let data = temp.path().join("data");
        let exe = launcher_exe(temp.path());
        let trial = stage(temp.path(), &data);
        let updates = Updates::open_with(&data, true, &trial_args(&trial), &exe).unwrap();
        *updates.pending.lock().unwrap() = Some(tempfile::tempdir().unwrap());
        assert_eq!(updates.install(&data).unwrap_err(), "正在更新");
    }

    #[test]
    fn a_build_without_updates_rejects_update_checks() {
        let temp = tempfile::tempdir().unwrap();
        let data = temp.path().join("data");
        let exe = launcher_exe(temp.path());
        let updates = Updates::open_with(&data, false, &args(&[]), &exe).unwrap();
        let error = block_on(updates.check_update(&data)).unwrap_err();
        assert_eq!(error, "Updates disabled");
        let log = fs::read_to_string(data.join("update-check.log")).unwrap();
        assert!(log.contains("Updates disabled"));
    }

    fn block_on<F: std::future::Future>(future: F) -> F::Output {
        tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap()
            .block_on(future)
    }

    #[test]
    fn a_build_without_updates_ignores_the_trial_argument() {
        let temp = tempfile::tempdir().unwrap();
        let data = temp.path().join("data");
        let exe = launcher_exe(temp.path());
        let trial = stage(temp.path(), &data);
        let updates = Updates::open_with(&data, false, &trial_args(&trial), &exe).unwrap();
        let start = updates.start(&data).unwrap();
        assert!(!start.enabled);
        assert_eq!(start.result, "");
    }
}
