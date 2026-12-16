//! File logging shared by the desktop launcher, the CLI and its worker processes.
//!
//! Each process writes its own file under `logs/` in the data directory, so two processes never
//! interleave lines: `desktop.log`, `cli.log` and `updater.log`. A file rolls over to
//! `<name>.1.log` … `<name>.4.log` once it reaches five megabytes, so at most five files are kept.
//!
//! One record is one line: `2026-12-16T10:22:31.123 INFO  [module] message key=value`.
//! Logging is on by default in release builds; `GAME_LAUNCHER_LOG` and `GAME_LAUNCHER_LOG_FILE`
//! let a support run point a process at another file or level.

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Mutex, OnceLock};
use windows::Win32::System::SystemInformation::GetLocalTime;

/// Level override: `off`, `error`, `warn`, `info` or `debug`.
pub const LEVEL_ENV: &str = "GAME_LAUNCHER_LOG";
/// Log file override, used by the CLI and its workers instead of a flag.
pub const FILE_ENV: &str = "GAME_LAUNCHER_LOG_FILE";

const LIMIT: u64 = 5 * 1024 * 1024;
const KEPT: usize = 5;
const SETTINGS: &str = "logs.json";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    Off,
    Error,
    Warn,
    Info,
    Debug,
}

impl Level {
    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "off" | "none" => Some(Self::Off),
            "error" => Some(Self::Error),
            "warn" | "warning" => Some(Self::Warn),
            "info" => Some(Self::Info),
            "debug" | "trace" => Some(Self::Debug),
            _ => None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Error => "error",
            Self::Warn => "warn",
            Self::Info => "info",
            Self::Debug => "debug",
        }
    }

    fn code(self) -> u8 {
        match self {
            Self::Off => 0,
            Self::Error => 1,
            Self::Warn => 2,
            Self::Info => 3,
            Self::Debug => 4,
        }
    }

    fn from_code(code: u8) -> Self {
        match code {
            1 => Self::Error,
            2 => Self::Warn,
            3 => Self::Info,
            4 => Self::Debug,
            _ => Self::Off,
        }
    }

    fn filter(self) -> log::LevelFilter {
        match self {
            Self::Off => log::LevelFilter::Off,
            Self::Error => log::LevelFilter::Error,
            Self::Warn => log::LevelFilter::Warn,
            Self::Info => log::LevelFilter::Info,
            Self::Debug => log::LevelFilter::Debug,
        }
    }
}

/// The folder holding every process log, created on demand.
pub fn dir(data: &Path) -> PathBuf {
    data.join("logs")
}

/// The log file of one process, e.g. `desktop.log`.
pub fn path(data: &Path, process: &str) -> PathBuf {
    dir(data).join(format!("{process}.log"))
}

/// Level from the environment, before the settings file is consulted.
pub fn env_level() -> Option<Level> {
    std::env::var(LEVEL_ENV).ok().and_then(|value| Level::parse(&value))
}

/// File from the environment, used by the CLI and its workers.
pub fn env_file() -> Option<PathBuf> {
    std::env::var_os(FILE_ENV).map(PathBuf::from)
}

/// The level the desktop launcher should run at: the environment wins over the setting.
pub fn configured_level(data: &Path) -> Level {
    env_level().unwrap_or_else(|| Settings::load(data).level())
}

static LOGGER: OnceLock<&'static FileLogger> = OnceLock::new();

/// Install the process logger. Repeated calls only adjust the level.
pub fn install(file: &Path, level: Level) -> Result<()> {
    if LOGGER.get().is_some() {
        set_level(level);
        return Ok(());
    }
    let logger: &'static FileLogger = Box::leak(Box::new(FileLogger::open(file, level)?));
    log::set_logger(logger).map_err(|_| anyhow::anyhow!("无法安装日志记录器"))?;
    // The level is enforced per record by `FileLogger`, so accept every macro call.
    log::set_max_level(log::LevelFilter::Trace);
    let _ = LOGGER.set(logger);
    Ok(())
}

/// Change the level of an installed logger, taking effect on the next record.
pub fn set_level(level: Level) {
    if let Some(logger) = LOGGER.get() {
        logger.level.store(level.code(), Ordering::Relaxed);
    }
}

/// The level currently in effect; `off` before [`install`] succeeds.
pub fn level() -> Level {
    LOGGER
        .get()
        .map_or(Level::Off, |logger| Level::from_code(logger.level.load(Ordering::Relaxed)))
}

struct Output {
    file: File,
    written: u64,
}

struct FileLogger {
    path: PathBuf,
    out: Mutex<Output>,
    level: AtomicU8,
    limit: u64,
}

impl FileLogger {
    fn open(path: &Path, level: Level) -> Result<Self> {
        Self::with_limit(path, level, LIMIT)
    }

    fn with_limit(path: &Path, level: Level, limit: u64) -> Result<Self> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)
                .with_context(|| format!("无法创建日志目录 {}", parent.display()))?;
        }
        let file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
            .with_context(|| format!("无法打开日志文件 {}", path.display()))?;
        let written = file.metadata().map_or(0, |meta| meta.len());
        Ok(Self {
            path: path.to_owned(),
            out: Mutex::new(Output { file, written }),
            level: AtomicU8::new(level.code()),
            limit,
        })
    }

    fn write(&self, bytes: &[u8]) {
        let mut out = self.out.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        if out.written > 0 && out.written + bytes.len() as u64 > self.limit {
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

impl log::Log for FileLogger {
    fn enabled(&self, metadata: &log::Metadata) -> bool {
        Level::from_code(self.level.load(Ordering::Relaxed)).filter() >= metadata.level()
    }

    fn log(&self, record: &log::Record) {
        if !self.enabled(record.metadata()) {
            return;
        }
        let line = format!(
            "{} {:<5} [{}] {}\n",
            stamp(),
            record.level().as_str(),
            record.target(),
            record.args()
        );
        self.write(line.as_bytes());
    }

    fn flush(&self) {
        let mut out = self.out.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let _ = out.file.flush();
    }
}

fn stamp() -> String {
    let t = unsafe { GetLocalTime() };
    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}.{:03}",
        t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond, t.wMilliseconds
    )
}

/// What the player chose for this machine, kept in `logs.json`.
#[derive(Default, Deserialize, Serialize)]
pub struct Settings {
    #[serde(default)]
    pub level: String,
}

impl Settings {
    pub fn load(data: &Path) -> Self {
        fs::read(data.join(SETTINGS))
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default()
    }

    pub fn with_level(level: Level) -> Self {
        Self {
            level: level.label().to_owned(),
        }
    }

    /// The stored level, defaulting to `info` so a support log exists without setup.
    pub fn level(&self) -> Level {
        Level::parse(&self.level).unwrap_or(Level::Info)
    }

    pub fn save(&self, data: &Path) -> Result<()> {
        let mut temp = tempfile::NamedTempFile::new_in(data)?;
        serde_json::to_writer(&mut temp, self)?;
        temp.persist(data.join(SETTINGS))?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use log::Log;

    fn logger(path: &Path, level: Level) -> FileLogger {
        FileLogger::open(path, level).unwrap()
    }

    fn rolling(path: &Path) -> FileLogger {
        FileLogger::with_limit(path, Level::Info, 1024).unwrap()
    }

    fn record(logger: &FileLogger, message: &str) {
        logger.log(
            &log::Record::builder()
                .args(format_args!("{message}"))
                .level(log::Level::Info)
                .target("test")
                .build(),
        );
    }

    #[test]
    fn writes_one_line_per_record() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("logs").join("desktop.log");
        let logger = logger(&path, Level::Info);
        record(&logger, "第一个");
        record(&logger, "second key=value");
        let text = fs::read_to_string(&path).unwrap();
        let lines: Vec<_> = text.lines().collect();
        assert_eq!(lines.len(), 2, "one line per record: {text}");
        assert!(lines[0].ends_with("INFO  [test] 第一个"), "{text}");
        assert!(lines[1].ends_with("INFO  [test] second key=value"), "{text}");
        assert!(lines[0].contains('T') && lines[0].contains(':'), "{text}");
    }

    #[test]
    fn drops_records_below_the_level() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("logs").join("desktop.log");
        let logger = logger(&path, Level::Warn);
        record(&logger, "hidden");
        logger.log(
            &log::Record::builder()
                .args(format_args!("shown"))
                .level(log::Level::Error)
                .target("test")
                .build(),
        );
        let text = fs::read_to_string(&path).unwrap();
        assert!(!text.contains("hidden"), "{text}");
        assert!(text.contains("shown"), "{text}");
    }

    #[test]
    fn rotates_into_five_files() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("logs").join("desktop.log");
        let logger = rolling(&path);
        let padding = "x".repeat(100);
        for n in 0..200 {
            logger.write(format!("{n:05} {padding}
").as_bytes());
        }
        let folder = path.parent().unwrap();
        let mut files: Vec<_> = fs::read_dir(folder)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        files.sort();
        assert_eq!(files, ["desktop.1.log", "desktop.2.log", "desktop.3.log", "desktop.4.log", "desktop.log"]);
        let first = |file: PathBuf| -> u32 {
            fs::read_to_string(file)
                .unwrap()
                .split_whitespace()
                .next()
                .unwrap()
                .parse()
                .unwrap()
        };
        // The archives keep the newest four rotations, oldest first.
        let order: Vec<u32> = ["desktop.4.log", "desktop.3.log", "desktop.2.log", "desktop.1.log"]
            .iter()
            .map(|name| first(folder.join(name)))
            .chain([first(path.clone())])
            .collect();
        assert!(order.windows(2).all(|pair| pair[0] < pair[1]), "{order:?}");
        assert!(order[0] > 0, "older rotations are dropped: {order:?}");
        assert!(*order.last().unwrap() < 200, "{order:?}");
    }

    #[test]
    fn parses_levels() {
        assert_eq!(Level::parse("INFO"), Some(Level::Info));
        assert_eq!(Level::parse(" warning "), Some(Level::Warn));
        assert_eq!(Level::parse("off"), Some(Level::Off));
        assert_eq!(Level::parse("verbose"), None);
        assert_eq!(Settings::default().level(), Level::Info);
        assert_eq!(Settings::with_level(Level::Debug).level(), Level::Debug);
    }
}
