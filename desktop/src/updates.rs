use crate::Desktop;
use anyhow::{Context, Result, ensure};
use game_launcher::update::*;
use std::{
    env, fs,
    path::{Path, PathBuf},
    sync::{
        Mutex,
        atomic::{AtomicU64, Ordering},
    },
    time::Duration,
};
use tauri::{Manager, State};

pub struct Updates {
    guard: Mutex<Option<fs::File>>,
    trial: Option<PathBuf>,
    pending: Mutex<Option<tempfile::TempDir>>,
    progress: AtomicU64,
}
impl Updates {
    pub fn open(data: &Path) -> Result<Self> {
        let mut args = env::args_os().skip(1);
        let trial = if KEY.is_some() && args.next().as_deref() == Some("--update-trial".as_ref()) {
            let dir = PathBuf::from(args.next().context("No trial directory")?);
            ensure!(
                dir.parent() == env::current_exe()?.parent()
                    && dir
                        .file_name()
                        .unwrap()
                        .to_string_lossy()
                        .starts_with(".launcher-update-")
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
        })
    }
}

#[tauri::command]
pub fn update_start(
    state: State<Updates>,
    desktop: State<Desktop>,
) -> Result<(&'static str, bool, &'static str), String> {
    let mut guard = state.guard.lock().unwrap();
    let mut message = "";
    if guard.is_none() {
        let dir = state.trial.as_ref().unwrap();
        fs::write(dir.join("ready"), []).map_err(|e| e.to_string())?;
        for _ in 0..300 {
            if dir.join("commit").is_file() {
                if let Ok(file) = usage(&desktop.directory) {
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
            std::thread::sleep(Duration::from_secs(3));
            for name in FILES {
                let _ = fs::remove_file(stage.join("previous").join(name));
            }
            let _ = fs::remove_dir(stage.join("previous"));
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
            let _ = fs::remove_dir(stage);
        });
    } else if env::args_os().nth(1).as_deref() == Some("--update-failed".as_ref()) {
        message = "failed";
    }
    Ok((CURRENT, KEY.is_some(), message))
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
        if let Some(p) = progress {
            p.store(
                (100 * bytes.len() as u64 / total.max(1)).min(99),
                Ordering::Relaxed,
            );
        }
    }
    Ok(bytes)
}

async fn download(updates: &Updates, data: &Path) -> Result<Option<String>> {
    ensure!(KEY.is_some(), "Updates disabled");
    log::info!(target: "updates", "检查更新");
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
    let exe = env::current_exe()?;
    let dir = exe.parent().unwrap();
    let stage = tempfile::Builder::new()
        .prefix(".launcher-update-")
        .tempdir_in(dir)?;
    let bytes = read(&client, &manifest.url(), LIMIT, Some(&updates.progress)).await?;
    manifest.verify(&bytes)?;
    fs::write(stage.path().join("latest.json"), raw)?;
    fs::write(stage.path().join("download.zip"), bytes)?;
    fs::copy(dir.join(FILES[2]), stage.path().join("worker.exe"))?;
    log::info!(target: "updates", "更新已就绪 version={}", manifest.version);
    *updates.pending.lock().unwrap() = Some(stage);
    Ok(Some(manifest.version))
}
#[tauri::command]
pub async fn check_update(app: tauri::AppHandle) -> Result<Option<String>, String> {
    let data = &app.state::<Desktop>().directory;
    download(&app.state::<Updates>(), data).await.map_err(|e| {
        let text = format!("{e:#}");
        log::warn!(target: "updates", "检查更新失败 · {text}");
        let _ = fs::write(data.join("update-check.log"), &text);
        e.to_string()
    })
}
#[tauri::command]
pub fn update_progress(state: State<Updates>) -> u64 {
    state.progress.load(Ordering::Relaxed)
}

#[tauri::command]
pub fn install_update(
    app: tauri::AppHandle,
    state: State<Updates>,
    desktop: State<Desktop>,
) -> Result<bool, String> {
    let mut pending = state.pending.lock().unwrap();
    log::info!(target: "updates", "安装更新");
    let stage = pending.as_ref().ok_or("没有待安装的更新")?;
    let mut guard = state.guard.lock().unwrap();
    let file = guard.as_mut().ok_or("正在更新")?;
    file.unlock().map_err(|e| e.to_string())?;
    if file.try_lock().is_err() {
        file.lock_shared().map_err(|e| e.to_string())?;
        return Ok(false);
    }
    let root = stage.path().parent().unwrap();
    if let Err(e) = std::process::Command::new(stage.path().join("worker.exe"))
        .arg(root)
        .env("GAME_LAUNCHER_DATA_DIR", &desktop.directory)
        .spawn()
    {
        log::error!(target: "updates", "无法启动更新程序 · {e}");
        let _ = file.unlock();
        let _ = file.lock_shared();
        return Err(e.to_string());
    }
    let _ = pending.take().unwrap().keep();
    app.exit(0);
    Ok(true)
}
#[tauri::command]
pub fn release_page() -> Result<(), String> {
    std::process::Command::new("explorer.exe")
        .arg(REPO)
        .spawn()
        .map(|_| ())
        .map_err(|e| e.to_string())
}
