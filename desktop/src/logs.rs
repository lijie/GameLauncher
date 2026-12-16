//! Release-visible logging: where the files are, how to open them and how a crash is reported.
//!
//! The launcher writes `logs/desktop.log` in the data directory at `info` by default, so a
//! support log already exists when something goes wrong. The player can raise it to `debug`
//! from 关于与更新; `GAME_LAUNCHER_LOG` overrides that for one run.

use crate::Desktop;
use game_launcher::logging::{self, Level};
use serde::Serialize;
use std::path::{Path, PathBuf};
use tauri::State;
use windows_sys::Win32::System::Registry::{
    HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    IDYES, MB_ICONERROR, MB_YESNO, MessageBoxW,
};

/// Install the panic hook before the data directory is known, so an early failure is visible.
pub(super) fn hook() {
    set_hook(None);
}

/// Open the log file, point the panic hook at it and record the environment this run started in.
pub(super) fn init(directory: &Path) {
    let file = logging::path(directory, "desktop");
    let level = logging::configured_level(directory);
    if let Err(error) = logging::install(&file, level) {
        // Without a file the launcher still runs; keep the player informed instead of silent.
        prompt(&format!(
            "无法写入日志文件，遇到问题时可从「关于与更新」联系开发者。\n\n{error:#}"
        ));
    }
    set_hook(Some(logging::dir(directory)));
    log::info!(
        target: "desktop",
        "启动 version={} windows={} arch={} pid={} exe={} data={} log={} level={}",
        env!("CARGO_PKG_VERSION"),
        windows_version(),
        std::env::consts::ARCH,
        std::process::id(),
        std::env::current_exe().map_or_else(|_| "?".to_owned(), |path| path.display().to_string()),
        directory.display(),
        file.display(),
        logging::level().label()
    );
}

fn set_hook(folder: Option<PathBuf>) {
    std::panic::set_hook(Box::new(move |info| {
        let backtrace = std::backtrace::Backtrace::force_capture();
        log::error!(target: "panic", "{info}\n{backtrace}");
        let Some(folder) = folder.as_ref() else {
            prompt("游戏启动器遇到内部错误，无法开始记录日志。");
            return;
        };
        if prompt(&format!(
            "游戏启动器遇到内部错误，详细信息已写入日志。\n\n日志文件夹：{}\n\n是否打开日志文件夹？",
            folder.display()
        )) {
            let _ = reveal(folder);
        }
    }));
}

#[derive(Serialize)]
pub(super) struct LogSettings {
    level: String,
    folder: String,
}

#[tauri::command]
pub(super) fn log_settings(state: State<'_, Desktop>) -> LogSettings {
    LogSettings {
        level: logging::level().label().to_owned(),
        folder: logging::dir(&state.directory).display().to_string(),
    }
}

#[tauri::command]
pub(super) fn save_log_level(state: State<'_, Desktop>, level: String) -> Result<String, String> {
    let level = Level::parse(&level).ok_or("未知的日志级别")?;
    logging::Settings::with_level(level)
        .save(&state.directory)
        .map_err(|error| format!("{error:#}"))?;
    logging::set_level(level);
    log::info!(target: "desktop", "日志级别改为 {}", level.label());
    Ok(level.label().to_owned())
}

#[tauri::command]
pub(super) fn open_logs(state: State<'_, Desktop>) -> Result<(), String> {
    reveal(&logging::dir(&state.directory))
}

/// Errors the page cannot show on its own, such as a command that rejected while no form was open.
#[tauri::command]
pub(super) fn ui_log(level: String, message: String) {
    let level = match level.as_str() {
        "error" => log::Level::Error,
        "warn" => log::Level::Warn,
        "debug" => log::Level::Debug,
        _ => log::Level::Info,
    };
    log::log!(target: "ui", level, "{message}");
}

pub(super) fn reveal(folder: &Path) -> Result<(), String> {
    std::fs::create_dir_all(folder).map_err(|error| error.to_string())?;
    std::process::Command::new("explorer.exe")
        .arg(folder)
        .spawn()
        .map(|_| ())
        .map_err(|error| error.to_string())
}

fn wide(value: &str) -> Vec<u16> {
    value.encode_utf16().chain([0]).collect()
}

fn prompt(text: &str) -> bool {
    let text = wide(text);
    let title = wide("游戏启动器");
    let answer = unsafe {
        MessageBoxW(
            std::ptr::null_mut(),
            text.as_ptr(),
            title.as_ptr(),
            MB_YESNO | MB_ICONERROR,
        )
    };
    answer == IDYES
}

/// Windows 10 22H2 reports itself as `10.0.19045`; Windows 11 reports `10.0.22631` but names
/// itself differently in the registry, so both halves are recorded.
fn windows_version() -> String {
    const KEY: &str = "SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion";
    let key = wide(KEY);
    match (registry_value(&key, "DisplayVersion"), registry_value(&key, "CurrentBuild")) {
        (Some(display), Some(build)) => format!("{display}.{build}"),
        (Some(display), None) => display,
        (None, Some(build)) => format!("build {build}"),
        (None, None) => "unknown".to_owned(),
    }
}

fn registry_value(key: &[u16], name: &str) -> Option<String> {
    let name = wide(name);
    let mut size = 0u32;
    let status = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            key.as_ptr(),
            name.as_ptr(),
            RRF_RT_REG_SZ,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            &mut size,
        )
    };
    if status != 0 || size == 0 {
        return None;
    }
    let mut buffer = vec![0u16; (size as usize).div_ceil(2)];
    let status = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            key.as_ptr(),
            name.as_ptr(),
            RRF_RT_REG_SZ,
            std::ptr::null_mut(),
            buffer.as_mut_ptr().cast(),
            &mut size,
        )
    };
    if status != 0 {
        return None;
    }
    let end = buffer.iter().position(|&unit| unit == 0).unwrap_or(buffer.len());
    Some(String::from_utf16_lossy(&buffer[..end]))
}
