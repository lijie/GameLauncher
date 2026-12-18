//! Release-visible logging ported from `desktop/src/logs.rs`.
//!
//! `logs/desktop.log` in the data directory gets every record at `info` by default, so a support
//! log already exists when something goes wrong. The player can raise it to `debug` from
//! 关于与更新; `GAME_LAUNCHER_LOG` overrides that for one run.
//!
//! The desktop release host already owns the global `log` logger (for its own `app.log`), so
//! `game_launcher::logging::install` cannot take it over there. In that case the launcher writes
//! its own records to `desktop.log` through the private logger below instead.

use crate::types::LogSettings;
use game_launcher::logging::{self, Level};
use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::{Mutex, OnceLock};
use windows_sys::Win32::Foundation::SYSTEMTIME;
use windows_sys::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW};
use windows_sys::Win32::System::SystemInformation::GetLocalTime;
use windows_sys::Win32::UI::WindowsAndMessaging::{IDYES, MB_ICONERROR, MB_YESNO, MessageBoxW};

const LIMIT: u64 = 5 * 1024 * 1024;
const KEPT: usize = 5;

/// A log record's severity.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Severity {
    Error,
    Warn,
    Info,
    Debug,
}

impl Severity {
    fn code(self) -> u8 {
        match self {
            Self::Error => 1,
            Self::Warn => 2,
            Self::Info => 3,
            Self::Debug => 4,
        }
    }

    fn core_level(self) -> log::Level {
        match self {
            Self::Error => log::Level::Error,
            Self::Warn => log::Level::Warn,
            Self::Info => log::Level::Info,
            Self::Debug => log::Level::Debug,
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Error => "ERROR",
            Self::Warn => "WARN",
            Self::Info => "INFO",
            Self::Debug => "DEBUG",
        }
    }
}

fn level_code(level: Level) -> u8 {
    match level {
        Level::Off => 0,
        Level::Error => 1,
        Level::Warn => 2,
        Level::Info => 3,
        Level::Debug => 4,
    }
}

fn level_from_code(code: u8) -> Level {
    match code {
        1 => Level::Error,
        2 => Level::Warn,
        3 => Level::Info,
        4 => Level::Debug,
        _ => Level::Off,
    }
}

/// Whether the configured level lets a record of `severity` through.
fn allows(level: Level, severity: Severity) -> bool {
    level_code(level) >= severity.code()
}

/// Whether the core crate's `logging` logger owns the process logger and writes `desktop.log`.
static CORE: AtomicBool = AtomicBool::new(false);
/// The launcher's own level, used when the host owns the `log` facade.
static LEVEL: AtomicU8 = AtomicU8::new(3);

struct Output {
    file: File,
    written: u64,
}

struct Logger {
    path: PathBuf,
    out: Mutex<Output>,
}

impl Logger {
    fn open(path: &Path) -> std::io::Result<Self> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let file = OpenOptions::new().create(true).append(true).open(path)?;
        let written = file.metadata().map_or(0, |meta| meta.len());
        Ok(Self {
            path: path.to_owned(),
            out: Mutex::new(Output { file, written }),
        })
    }

    fn write(&self, bytes: &[u8]) {
        let mut out = self.out.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        if out.written > 0 && out.written + bytes.len() as u64 > LIMIT {
            self.rotate(&mut out);
        }
        if out.file.write_all(bytes).is_ok() {
            out.written += bytes.len() as u64;
            // Keep the tail of a crashed run on disk instead of in a buffer.
            let _ = out.file.flush();
        }
    }

    fn rotate(&self, out: &mut Output) {
        let folder = self.path.parent().unwrap_or(Path::new("."));
        let name = self
            .path
            .file_stem()
            .and_then(|stem| stem.to_str())
            .unwrap_or("launcher")
            .to_owned();
        let archived = |n: usize| folder.join(format!("{name}.{n}.log"));
        let _ = fs::remove_file(archived(KEPT - 1));
        for n in (1..KEPT - 1).rev() {
            let _ = fs::rename(archived(n), archived(n + 1));
        }
        let _ = fs::rename(&self.path, archived(1));
        out.written = 0;
        if let Ok(file) = OpenOptions::new().create(true).append(true).open(&self.path) {
            out.file = file;
        }
    }
}

static LOGGER: OnceLock<Logger> = OnceLock::new();

fn stamp() -> String {
    let mut time = SYSTEMTIME::default();
    // SAFETY: `time` is a valid out pointer for the duration of the call.
    unsafe {
        GetLocalTime(&mut time);
    }
    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}.{:03}",
        time.wYear,
        time.wMonth,
        time.wDay,
        time.wHour,
        time.wMinute,
        time.wSecond,
        time.wMilliseconds
    )
}

fn write(severity: Severity, target: &str, message: &str) {
    if CORE.load(Ordering::Relaxed) {
        log::log!(target: target, severity.core_level(), "{message}");
        return;
    }
    let level = level_from_code(LEVEL.load(Ordering::Relaxed));
    if !allows(level, severity) {
        return;
    }
    let Some(logger) = LOGGER.get() else {
        return;
    };
    let line = format!("{} {:<5} [{}] {}\n", stamp(), severity.label(), target, message);
    logger.write(line.as_bytes());
}

/// Records an error line in the desktop log.
pub fn error(target: &str, message: &str) {
    write(Severity::Error, target, message);
}

/// Records a warning line in the desktop log.
pub fn warn(target: &str, message: &str) {
    write(Severity::Warn, target, message);
}

/// Records an info line in the desktop log.
pub fn info(target: &str, message: &str) {
    write(Severity::Info, target, message);
}

/// Records a debug line in the desktop log, shown only when the level is `debug`.
pub fn debug(target: &str, message: &str) {
    write(Severity::Debug, target, message);
}

/// Install the panic hook before the data directory is known, so an early failure is visible.
pub fn hook() {
    set_hook(None);
}

/// Open the log file, point the panic hook at it and record the environment this run started in.
pub fn init(directory: &Path) {
    let file = logging::path(directory, "desktop");
    let level = logging::configured_level(directory);
    LEVEL.store(level_code(level), Ordering::Relaxed);
    if logging::install(&file, level).is_ok() {
        CORE.store(true, Ordering::Relaxed);
    } else {
        // The nsh host owns the global `log` logger; keep the launcher's own file for its records.
        match Logger::open(&file) {
            Ok(logger) => {
                let _ = LOGGER.set(logger);
            }
            Err(error) => {
                prompt(&format!(
                    "无法写入日志文件，遇到问题时可从「关于与更新」联系开发者。\n\n{error:#}"
                ));
            }
        }
    }
    set_hook(Some(logging::dir(directory)));
    info(
        "desktop",
        &format!(
            "启动 version={} windows={} arch={} pid={} exe={} data={} log={} level={}",
            game_launcher::update::CURRENT,
            windows_version(),
            std::env::consts::ARCH,
            std::process::id(),
            std::env::current_exe().map_or_else(|_| "?".to_owned(), |path| path.display().to_string()),
            directory.display(),
            file.display(),
            level.label()
        ),
    );
}

fn set_hook(folder: Option<PathBuf>) {
    std::panic::set_hook(Box::new(move |info| {
        let backtrace = std::backtrace::Backtrace::force_capture();
        error("panic", &format!("{info}\n{backtrace}"));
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

/// The current log level and the log folder, for the settings page.
pub fn settings(directory: &Path) -> LogSettings {
    let level = if CORE.load(Ordering::Relaxed) {
        logging::level()
    } else {
        level_from_code(LEVEL.load(Ordering::Relaxed))
    };
    LogSettings {
        level: level.label().to_owned(),
        folder: logging::dir(directory).display().to_string(),
    }
}

/// Saves the level for this machine and applies it at once; the canonical label.
pub fn save_level(directory: &Path, level: &str) -> Result<String, String> {
    let level = Level::parse(level).ok_or("未知的日志级别")?;
    logging::Settings::with_level(level)
        .save(directory)
        .map_err(|error| format!("{error:#}"))?;
    LEVEL.store(level_code(level), Ordering::Relaxed);
    logging::set_level(level);
    info("desktop", &format!("日志级别改为 {}", level.label()));
    Ok(level.label().to_owned())
}

/// Opens the log folder in Explorer, creating it first when missing.
pub fn open_folder(directory: &Path) -> Result<(), String> {
    reveal(&logging::dir(directory))
}

/// Reports an error the page cannot show on its own to the shared desktop log.
pub fn ui_log(level: &str, message: &str) {
    let severity = match level {
        "error" => Severity::Error,
        "warn" => Severity::Warn,
        "debug" => Severity::Debug,
        _ => Severity::Info,
    };
    write(severity, "ui", message);
}

fn reveal(folder: &Path) -> Result<(), String> {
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
    match (
        registry_value(&key, "DisplayVersion"),
        registry_value(&key, "CurrentBuild"),
    ) {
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
    let end = buffer
        .iter()
        .position(|&unit| unit == 0)
        .unwrap_or(buffer.len());
    Some(String::from_utf16_lossy(&buffer[..end]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_log_folder_is_logs_under_the_data_directory() {
        let data = Path::new(r"C:\Data");
        assert_eq!(logging::dir(data), PathBuf::from(r"C:\Data").join("logs"));
    }

    #[test]
    fn saving_the_log_level_writes_the_setting_and_returns_its_label() {
        let temp = tempfile::tempdir().unwrap();
        assert_eq!(logging::Settings::load(temp.path()).level(), Level::Info);

        assert_eq!(save_level(temp.path(), " DEBUG ").unwrap(), "debug");
        assert_eq!(logging::Settings::load(temp.path()).level(), Level::Debug);

        assert_eq!(save_level(temp.path(), "info").unwrap(), "info");
        assert_eq!(logging::Settings::load(temp.path()).level(), Level::Info);
        // Leave the shared level at its default for other tests.
        LEVEL.store(level_code(Level::Info), Ordering::Relaxed);
    }

    #[test]
    fn saving_an_unknown_log_level_is_refused() {
        let temp = tempfile::tempdir().unwrap();
        assert_eq!(
            save_level(temp.path(), "verbose").unwrap_err(),
            "未知的日志级别"
        );
        assert_eq!(logging::Settings::load(temp.path()).level(), Level::Info);
    }

    #[test]
    fn the_log_level_filters_lower_severity_lines() {
        assert!(allows(Level::Info, Severity::Info));
        assert!(allows(Level::Info, Severity::Warn));
        assert!(allows(Level::Info, Severity::Error));
        assert!(!allows(Level::Info, Severity::Debug));
        assert!(allows(Level::Debug, Severity::Debug));
        assert!(allows(Level::Debug, Severity::Info));
        assert!(!allows(Level::Error, Severity::Warn));
        assert!(allows(Level::Error, Severity::Error));
        assert!(!allows(Level::Off, Severity::Error));
    }

    #[test]
    fn the_private_logger_writes_lines() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("logs").join("desktop.log");
        let logger = Logger::open(&path).unwrap();
        logger.write(b"first\n");
        logger.write(b"second\n");
        let text = fs::read_to_string(&path).unwrap();
        assert_eq!(text.lines().collect::<Vec<_>>(), vec!["first", "second"]);
    }
}
