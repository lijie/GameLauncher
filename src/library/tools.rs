//! External tools: Cheat Engine discovery, trainer timing and the pre-run gate.
//! Discovery only finds paths. It never grants trust, elevates or edits security settings.
use super::Library;
use super::catalog::Kind;
use super::packages::RuntimeCopy;
use anyhow::{Context, Result, bail, ensure};
use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};
use std::ffi::OsString;
use std::path::{Path, PathBuf};

pub const CE_SITE: &str = "https://www.cheatengine.org/";
/// Verified in stage 00: the x64 engine keeps its own process and window.
const ENGINES: [&str; 3] = [
    "cheatengine-x86_64.exe",
    "cheatengine-x86_64-SSE4-AVX2.exe",
    "cheatengine-i386.exe",
];
const ENTRY: &str = "Cheat Engine.exe";
pub(crate) const MAX_DELAY: u32 = 600;

pub(super) fn migrate(db: &rusqlite::Connection) -> Result<()> {
    db.execute_batch(
        "CREATE TABLE local_tools (name TEXT PRIMARY KEY NOT NULL, path TEXT NOT NULL);
         CREATE TABLE cheat_timing (
             resource_id TEXT PRIMARY KEY NOT NULL REFERENCES cheat_resources(id),
             timing TEXT NOT NULL
         );
         PRAGMA user_version = 11;",
    )?;
    Ok(())
}

/// Version 12: one row per tool the launcher was asked to open for a game.
pub(super) fn migrate_runs(db: &rusqlite::Connection) -> Result<()> {
    db.execute_batch(
        "CREATE TABLE tool_runs (
             id INTEGER PRIMARY KEY,
             game_id INTEGER NOT NULL REFERENCES games(id),
             session_id INTEGER REFERENCES play_sessions(id),
             resource_id TEXT NOT NULL,
             version_id TEXT NOT NULL,
             name TEXT NOT NULL,
             timing TEXT NOT NULL,
             while_running INTEGER NOT NULL,
             requested_unix_ms INTEGER NOT NULL,
             outcome TEXT NOT NULL,
             detail TEXT,
             ended TEXT
         );
         CREATE INDEX tool_runs_by_game ON tool_runs(game_id, id);
         PRAGMA user_version = 12;",
    )?;
    Ok(())
}

/// Version 13: the player's explicit per-device choice to always launch with cheats,
/// and the save versions that bracket a session (restore point before, save after).
pub(super) fn migrate_launch(db: &rusqlite::Connection) -> Result<()> {
    db.execute_batch(
        "CREATE TABLE local_cheat_preference (
             game_id INTEGER PRIMARY KEY NOT NULL REFERENCES games(id)
         );
         ALTER TABLE play_sessions ADD COLUMN restore_point TEXT;
         ALTER TABLE play_sessions ADD COLUMN exit_save TEXT;
         ALTER TABLE tool_runs ADD COLUMN release TEXT;
         PRAGMA user_version = 13;",
    )?;
    Ok(())
}

/// How the play button launches a game on this device, and what a cheat launch opens.
#[derive(Debug, Serialize)]
pub struct CheatPlan {
    /// Set only by the player for this device. Launches never change it.
    pub always: bool,
    /// The effective default version, if it is something that can be opened.
    pub tool: Option<PlannedTool>,
    /// Why there is nothing to open, when `tool` is None.
    pub reason: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct PlannedTool {
    pub resource: String,
    pub version: String,
    pub name: String,
    pub kind: Kind,
    pub timing: Timing,
}

/// What happened to the request. `Opened` only means Windows started a process;
/// it never claims the table loaded or any cheat took effect.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RunOutcome {
    Opened,
    Failed,
    /// A delayed tool whose game exited first.
    Cancelled,
}

/// How a started tool left the session.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RunEnd {
    /// The started process was gone before the launcher asked it to close.
    ExitedFirst,
    /// It closed after a normal close request.
    Closed,
    /// Still open after the request, for example at an unsaved-changes prompt.
    KeptOpen,
    /// No window of the started process could be asked to close, so it was left alone.
    NotClosable,
}

#[derive(Debug, Clone, Serialize)]
pub struct ToolRun {
    pub id: i64,
    /// None when the game never started.
    pub session_id: Option<i64>,
    pub resource_id: String,
    pub version_id: String,
    pub name: String,
    /// The version label when the run was requested, kept as a snapshot.
    pub release: Option<String>,
    pub timing: Timing,
    /// Opened separately while the game was already running, without a restore point.
    pub while_running: bool,
    pub requested_unix_ms: u64,
    pub outcome: RunOutcome,
    pub detail: Option<String>,
    pub end: Option<RunEnd>,
}

fn to_column<T: Serialize>(value: &T) -> Result<String> {
    Ok(serde_json::to_string(value)?)
}

/// One play session with tools, or one request whose game never started.
/// Only what was requested is recorded; nothing claims a cheat took effect.
#[derive(Debug, Serialize)]
pub struct CheatSession {
    pub session_id: Option<i64>,
    pub started_unix_ms: u64,
    /// None while the game is running or when it never started.
    pub duration_ms: Option<u64>,
    /// The game has not exited yet.
    pub running: bool,
    /// Save version kept before any process started. None when opened while running
    /// or when nothing could be kept.
    pub restore_point: Option<String>,
    /// Save version written after the game exited.
    pub exit_save: Option<String>,
    pub runs: Vec<ToolRun>,
}

fn from_column<T: serde::de::DeserializeOwned>(raw: String) -> rusqlite::Result<T> {
    serde_json::from_str(&raw).map_err(|e| rusqlite::Error::ToSqlConversionFailure(e.into()))
}

/// Path hints read from the system. Tests inject their own.
#[derive(Default, Debug)]
pub struct Clues {
    pub install_dirs: Vec<PathBuf>,
    /// Raw `.ct` open command. Only the program path is used, never the command itself.
    pub association: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum CeState {
    NotFound,
    Detected,
    Chosen,
    /// The chosen path no longer exists on this device.
    Stale,
}

#[derive(Debug, Serialize)]
pub struct CheatEngine {
    pub state: CeState,
    /// The program that will receive the table.
    pub engine: Option<PathBuf>,
    pub engine_version: Option<String>,
    /// The launcher entry that hands off to an engine and exits.
    pub entry: Option<PathBuf>,
    pub entry_version: Option<String>,
    pub configured: Option<PathBuf>,
    pub site: &'static str,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "mode", rename_all = "snake_case")]
pub enum Timing {
    BeforeGame,
    #[default]
    AfterGame,
    Delay {
        seconds: u32,
    },
    Manual,
}

fn same_name(path: &Path, name: &str) -> bool {
    path.file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| n.eq_ignore_ascii_case(name))
}

/// Resolve an install folder or a selected EXE to the engine and the launcher entry.
fn resolve(path: &Path) -> Option<(PathBuf, Option<PathBuf>)> {
    let (dir, selected) = if path.is_dir() {
        (path, None)
    } else if path.is_file() {
        (path.parent()?, Some(path))
    } else {
        return None;
    };
    let entry = Some(dir.join(ENTRY)).filter(|p| p.is_file());
    if let Some(selected) = selected
        && ENGINES.iter().any(|e| same_name(selected, e))
    {
        return Some((selected.to_owned(), entry));
    }
    let engine = ENGINES.iter().map(|e| dir.join(e)).find(|p| p.is_file());
    match (engine, selected) {
        (Some(engine), _) => Some((engine, entry)),
        // A renamed or portable engine: run what the player chose.
        (None, Some(selected)) => Some((selected.to_owned(), entry)),
        (None, None) => entry.map(|e| (e.clone(), Some(e))),
    }
}

fn association_program(command: &str) -> Option<PathBuf> {
    let command = command.trim();
    let program = match command.strip_prefix('"') {
        Some(rest) => rest.split_once('"')?.0,
        None => {
            let end = command.to_ascii_lowercase().find(".exe")? + 4;
            &command[..end]
        }
    };
    Some(PathBuf::from(program))
}

impl Library {
    fn configured_engine(&self) -> Result<Option<PathBuf>> {
        Ok(self
            .0
            .query_row(
                "SELECT path FROM local_tools WHERE name = 'cheat_engine'",
                [],
                |r| r.get::<_, String>(0),
            )
            .optional()?
            .map(PathBuf::from))
    }

    /// Store a device-local CE path, or clear it to return to discovery.
    pub fn choose_cheat_engine(&self, path: Option<&Path>) -> Result<()> {
        let Some(path) = path else {
            self.0
                .execute("DELETE FROM local_tools WHERE name = 'cheat_engine'", [])?;
            return Ok(());
        };
        let path = std::path::absolute(path)?;
        ensure!(
            path.is_file()
                && path
                    .extension()
                    .is_some_and(|e| e.eq_ignore_ascii_case("exe")),
            "请选择 Cheat Engine 程序（.exe）"
        );
        let text = path.to_str().context("路径包含无法保存的字符")?;
        self.0.execute(
            "INSERT INTO local_tools VALUES ('cheat_engine', ?1)
             ON CONFLICT(name) DO UPDATE SET path = excluded.path",
            [text],
        )?;
        Ok(())
    }

    pub fn cheat_engine(&self, clues: &Clues) -> Result<CheatEngine> {
        let configured = self.configured_engine()?;
        let (state, found) = match &configured {
            Some(path) => match resolve(path) {
                Some(found) => (CeState::Chosen, Some(found)),
                None => (CeState::Stale, None),
            },
            None => {
                let found = clues
                    .install_dirs
                    .iter()
                    .cloned()
                    .chain(clues.association.as_deref().and_then(association_program))
                    .find_map(|p| resolve(&p));
                let state = if found.is_some() {
                    CeState::Detected
                } else {
                    CeState::NotFound
                };
                (state, found)
            }
        };
        let (engine, entry) = found.map_or((None, None), |(e, entry)| (Some(e), entry));
        Ok(CheatEngine {
            state,
            engine_version: engine.as_deref().and_then(file_version),
            entry_version: entry.as_deref().and_then(file_version),
            engine,
            entry,
            configured,
            site: CE_SITE,
        })
    }

    fn resource_metadata(&self, resource: &str) -> Result<super::catalog::Metadata> {
        Ok(self
            .cheat_resources()?
            .into_iter()
            .find(|r| r.id == resource)
            .context("找不到资源")?
            .metadata)
    }

    fn resource_kind(&self, resource: &str) -> Result<Kind> {
        Ok(self.resource_metadata(resource)?.kind)
    }

    pub fn trainer_timing(&self, resource: &str) -> Result<Timing> {
        let raw: Option<String> = self
            .0
            .query_row(
                "SELECT timing FROM cheat_timing WHERE resource_id = ?1",
                [resource],
                |r| r.get(0),
            )
            .optional()?;
        Ok(match raw {
            Some(raw) => serde_json::from_str(&raw)?,
            None => Timing::default(),
        })
    }

    pub fn set_trainer_timing(&mut self, resource: &str, timing: Timing) -> Result<()> {
        if let Timing::Delay { seconds } = timing {
            ensure!(
                (1..=MAX_DELAY).contains(&seconds),
                "延迟需在 1–{MAX_DELAY} 秒之间"
            );
        }
        let kind = self.resource_kind(resource)?;
        ensure!(kind == Kind::Trainer, "只有 Trainer 可以设置启动顺序");
        self.0.execute(
            "INSERT INTO cheat_timing VALUES (?1, ?2)
             ON CONFLICT(resource_id) DO UPDATE SET timing = excluded.timing",
            params![resource, serde_json::to_string(&timing)?],
        )?;
        Ok(())
    }

    /// Why the chosen version cannot open, when the game build no longer matches the player's
    /// mark. A change asks for confirmation; it never edits the default.
    fn compatibility_block(&self, game: i64, version: &str) -> Result<Option<&'static str>> {
        let build = self.game_build(game)?;
        let compatibility = self.cheat_compatibility(game, version, &build)?;
        Ok(super::compatibility::block_reason(&compatibility))
    }

    /// The local launch preference and the effective default version for `game`.
    pub fn cheat_plan(&self, game: i64) -> Result<CheatPlan> {
        let always = self.0.query_row(
            "SELECT EXISTS(SELECT 1 FROM local_cheat_preference WHERE game_id = ?1)",
            [game],
            |row| row.get(0),
        )?;
        let (tool, reason) = match self.planned_tool(game)? {
            Ok(tool) => (Some(tool), None),
            Err(reason) => (None, Some(reason.to_owned())),
        };
        Ok(CheatPlan { always, tool, reason })
    }

    fn planned_tool(&self, game: i64) -> Result<Result<PlannedTool, &'static str>> {
        let defaults = self.cheat_defaults(game)?;
        let Some(version) = defaults.effective() else {
            return Ok(Err("尚未设置默认金手指，请在管理中为此游戏选择默认版本"));
        };
        let resource: String = self.0.query_row(
            "SELECT resource_id FROM cheat_versions WHERE id = ?1",
            [version],
            |row| row.get(0),
        )?;
        let metadata = self.resource_metadata(&resource)?;
        let timing = match metadata.kind {
            Kind::Text => return Ok(Err("默认资源是文本秘籍，只能查看和复制")),
            Kind::Link => return Ok(Err("默认资源仅有链接，没有可打开的文件")),
            Kind::Ct => Timing::AfterGame,
            Kind::Trainer => self.trainer_timing(&resource)?,
        };
        let downloaded = self
            .cheat_versions(&resource)?
            .iter()
            .any(|v| v.id == version && !v.data.files.is_empty());
        if !downloaded {
            return Ok(Err("默认版本的文件尚未下载"));
        }
        if let Some(reason) = self.compatibility_block(game, version)? {
            return Ok(Err(reason));
        }
        Ok(Ok(PlannedTool {
            resource,
            version: version.to_owned(),
            name: metadata.name,
            kind: metadata.kind,
            timing,
        }))
    }

    /// Only the player sets this, for the local installation on this device.
    pub fn set_cheat_preference(&self, game: i64, always: bool) -> Result<()> {
        if always {
            ensure!(
                self.0.query_row(
                    "SELECT EXISTS(SELECT 1 FROM installations WHERE game_id = ?1)",
                    [game],
                    |row| row.get::<_, bool>(0),
                )?,
                "请先配置本机安装"
            );
            self.0.execute(
                "INSERT OR IGNORE INTO local_cheat_preference VALUES (?1)",
                [game],
            )?;
        } else {
            self.0
                .execute("DELETE FROM local_cheat_preference WHERE game_id = ?1", [game])?;
        }
        Ok(())
    }

    /// Link the save versions that bracket a session: the restore point kept before
    /// any process started, and the save written after the game exited.
    pub(crate) fn record_session_saves(
        &self,
        session: i64,
        restore_point: Option<&str>,
        exit_save: Option<&str>,
    ) -> Result<()> {
        self.0.execute(
            "UPDATE play_sessions SET restore_point = COALESCE(?2, restore_point),
                 exit_save = COALESCE(?3, exit_save) WHERE id = ?1",
            params![session, restore_point, exit_save],
        )?;
        Ok(())
    }

    /// Cheat launches and tool requests, newest first: every session that kept a restore
    /// point or requested a tool, with its runs and the saves around it. Requests whose
    /// game never started stand alone.
    pub fn cheat_history(&self, game: i64) -> Result<Vec<CheatSession>> {
        let mut runs = self.tool_runs(game)?;
        let mut query = self.0.prepare(
            "SELECT id, started_unix_ms, duration_ms, ended_unix_ms IS NULL, restore_point, exit_save
             FROM play_sessions WHERE game_id = ?1 AND (restore_point IS NOT NULL
                 OR id IN (SELECT session_id FROM tool_runs WHERE game_id = ?1))",
        )?;
        let mut sessions = query
            .query_map([game], |r| {
                let running: bool = r.get(3)?;
                Ok(CheatSession {
                    session_id: Some(r.get(0)?),
                    started_unix_ms: r.get(1)?,
                    // Checkpoints fill the duration while the game runs; only a finished one counts.
                    duration_ms: if running { None } else { r.get(2)? },
                    running,
                    restore_point: r.get(4)?,
                    exit_save: r.get(5)?,
                    runs: Vec::new(),
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        for session in &mut sessions {
            session.runs = runs.extract_if(.., |run| run.session_id == session.session_id).collect();
        }
        sessions.extend(runs.into_iter().map(|run| CheatSession {
            session_id: None,
            started_unix_ms: run.requested_unix_ms,
            duration_ms: None,
            running: false,
            restore_point: None,
            exit_save: None,
            runs: vec![run],
        }));
        sessions.sort_by_key(|s| std::cmp::Reverse(s.started_unix_ms));
        Ok(sessions)
    }

    pub(crate) fn record_tool_run(
        &self,
        game: i64,
        session: Option<i64>,
        launch: &LaunchIdentity,
        while_running: bool,
        outcome: RunOutcome,
        detail: Option<&str>,
    ) -> Result<i64> {
        self.0.execute(
            "INSERT INTO tool_runs (game_id, session_id, resource_id, version_id, name, timing,
                 while_running, requested_unix_ms, outcome, detail, release)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
            params![
                game,
                session,
                launch.resource,
                launch.version,
                launch.name,
                to_column(&launch.timing)?,
                while_running,
                crate::session::unix_ms()?,
                to_column(&outcome)?,
                detail,
                launch.release
            ],
        )?;
        Ok(self.0.last_insert_rowid())
    }

    pub(crate) fn link_tool_run(&self, run: i64, session: i64) -> Result<()> {
        self.0.execute(
            "UPDATE tool_runs SET session_id = ?1 WHERE id = ?2",
            params![session, run],
        )?;
        Ok(())
    }

    pub(crate) fn end_tool_run(&self, run: i64, end: RunEnd) -> Result<()> {
        self.0.execute(
            "UPDATE tool_runs SET ended = ?1 WHERE id = ?2",
            params![to_column(&end)?, run],
        )?;
        Ok(())
    }

    /// Tool runs for a game, oldest first.
    pub fn tool_runs(&self, game: i64) -> Result<Vec<ToolRun>> {
        let mut query = self.0.prepare(
            "SELECT id, session_id, resource_id, version_id, name, timing, while_running,
                    requested_unix_ms, outcome, detail, ended, release
             FROM tool_runs WHERE game_id = ?1 ORDER BY id",
        )?;
        let rows = query.query_map([game], |r| {
            Ok(ToolRun {
                id: r.get(0)?,
                session_id: r.get(1)?,
                resource_id: r.get(2)?,
                version_id: r.get(3)?,
                name: r.get(4)?,
                timing: from_column(r.get(5)?)?,
                while_running: r.get(6)?,
                requested_unix_ms: r.get(7)?,
                outcome: from_column(r.get(8)?)?,
                detail: r.get(9)?,
                end: r.get::<_, Option<String>>(10)?.map(from_column).transpose()?,
                release: r.get(11)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Build a fresh copy and check trust, entry and CE. Nothing is started here.
    pub fn prepare_tool(&self, resource: &str, version: &str, clues: &Clues) -> Result<ToolLaunch> {
        let metadata = self.resource_metadata(resource)?;
        let kind = metadata.kind;
        match kind {
            Kind::Text => bail!("文本秘籍只显示和复制，不会运行"),
            Kind::Link => bail!("仅有链接，没有可运行的文件"),
            Kind::Ct | Kind::Trainer => {}
        }
        // A game change asks the player to confirm the version again before anything opens.
        if let Some(game) = self.version_game(version)?
            && let Some(reason) = self.compatibility_block(game, version)?
        {
            bail!("{reason}");
        }
        let release = self
            .cheat_versions(resource)?
            .into_iter()
            .find(|v| v.id == version)
            .map(|v| v.data.release)
            .filter(|release| !release.is_empty());
        let copy = self.create_runtime_copy(resource, version)?;
        let entry = self.verified_entry(&copy)?;
        let (program, args, working_directory, timing) = if kind == Kind::Ct {
            let ce = self.cheat_engine(clues)?;
            let engine = match (ce.state, ce.engine) {
                (CeState::Stale, _) => bail!("CE 路径已失效，请重新选择或改用自动发现"),
                (_, Some(engine)) => engine,
                (_, None) => bail!("未找到 Cheat Engine，请安装或手动选择"),
            };
            let cwd = engine.parent().context("无效 CE 路径")?.to_owned();
            // Tables are always requested once the game is running.
            (engine, vec![entry.clone().into_os_string()], cwd, Timing::AfterGame)
        } else {
            let cwd = entry.parent().context("无效运行入口")?.to_owned();
            (entry.clone(), vec![], cwd, self.trainer_timing(resource)?)
        };
        Ok(ToolLaunch {
            copy,
            entry,
            resource: resource.to_owned(),
            version: version.to_owned(),
            name: metadata.name,
            release,
            program,
            args,
            working_directory,
            timing,
        })
    }

    /// Recheck the copy, then open it the way Explorer would. Windows may still show
    /// its own consent prompt and CE keeps its script prompt.
    /// The returned tool owns the runtime copy; keep it until the tool exits.
    pub fn start_tool(&self, launch: ToolLaunch) -> Result<RunningTool> {
        ensure!(
            self.verified_entry(&launch.copy)? == launch.entry,
            "运行副本已变化，请重新确认"
        );
        ensure!(launch.program.is_file(), "工具程序已不存在，请重新检查 CE 设置");
        let process = shell::open(&launch.program, &launch.args, &launch.working_directory)?;
        Ok(RunningTool { process, launch })
    }
}

/// Keep this alive until the tool exits: it owns the runtime copy.
pub struct ToolLaunch {
    copy: RuntimeCopy,
    entry: PathBuf,
    pub resource: String,
    pub version: String,
    /// The resource name when the run was prepared, kept for the run record.
    pub name: String,
    pub release: Option<String>,
    pub program: PathBuf,
    pub args: Vec<OsString>,
    pub working_directory: PathBuf,
    pub timing: Timing,
}

/// What a run record keeps about the launch, available after the launch is consumed.
#[derive(Debug, Clone)]
pub struct LaunchIdentity {
    pub resource: String,
    pub version: String,
    pub name: String,
    pub release: Option<String>,
    pub timing: Timing,
}

impl ToolLaunch {
    pub fn identity(&self) -> LaunchIdentity {
        LaunchIdentity {
            resource: self.resource.clone(),
            version: self.version.clone(),
            name: self.name.clone(),
            release: self.release.clone(),
            timing: self.timing,
        }
    }

    pub fn directory(&self) -> &Path {
        self.copy.directory()
    }

    pub fn entry(&self) -> &Path {
        &self.entry
    }

    pub fn discard(self) -> Result<()> {
        self.copy.discard()
    }
}

/// A started tool together with the copy it reads. Dropping it closes only the
/// process handle and removes the copy, never the process itself.
pub struct RunningTool {
    pub process: shell::ToolProcess,
    pub launch: ToolLaunch,
}

pub use shell::ToolProcess;

pub(crate) fn file_version(path: &Path) -> Option<String> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::{
        GetFileVersionInfoSizeW, GetFileVersionInfoW, VS_FIXEDFILEINFO, VerQueryValueW,
    };
    let wide: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    // SAFETY: Buffers are sized by the API and outlive the returned pointer.
    unsafe {
        let size = GetFileVersionInfoSizeW(wide.as_ptr(), std::ptr::null_mut());
        if size == 0 {
            return None;
        }
        let mut buffer = vec![0u8; size as usize];
        if GetFileVersionInfoW(wide.as_ptr(), 0, size, buffer.as_mut_ptr().cast()) == 0 {
            return None;
        }
        let mut info: *mut std::ffi::c_void = std::ptr::null_mut();
        let mut len = 0u32;
        let root = [u16::from(b'\\'), 0];
        if VerQueryValueW(buffer.as_ptr().cast(), root.as_ptr(), &mut info, &mut len) == 0
            || info.is_null()
            || (len as usize) < size_of::<VS_FIXEDFILEINFO>()
        {
            return None;
        }
        // The buffer is a byte vector, so the struct may be unaligned.
        let info = std::ptr::read_unaligned(info.cast::<VS_FIXEDFILEINFO>());
        Some(format!(
            "{}.{}.{}.{}",
            info.dwFileVersionMS >> 16,
            info.dwFileVersionMS & 0xffff,
            info.dwFileVersionLS >> 16,
            info.dwFileVersionLS & 0xffff
        ))
    }
}

/// Read CE install folders and the `.ct` association from both registry views.
pub fn system_clues() -> Clues {
    registry::clues()
}

mod registry {
    use super::Clues;
    use std::path::PathBuf;
    use windows_sys::Win32::System::Registry::*;

    const UNINSTALL: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall";

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain([0]).collect()
    }

    fn string(root: HKEY, key: &str, value: Option<&str>, view: u32) -> Option<String> {
        let key = wide(key);
        let value = value.map(wide);
        let value_ptr = value.as_ref().map_or(std::ptr::null(), |v| v.as_ptr());
        let mut size = 0u32;
        let flags = RRF_RT_REG_SZ | view;
        // SAFETY: Sizes come from the first call; the buffer is u16-aligned.
        unsafe {
            if RegGetValueW(root, key.as_ptr(), value_ptr, flags, std::ptr::null_mut(),
                std::ptr::null_mut(), &mut size) != 0 || size == 0 {
                return None;
            }
            let mut buffer = vec![0u16; size as usize / 2 + 1];
            if RegGetValueW(root, key.as_ptr(), value_ptr, flags, std::ptr::null_mut(),
                buffer.as_mut_ptr().cast(), &mut size) != 0 {
                return None;
            }
            let end = buffer.iter().position(|&c| c == 0).unwrap_or(buffer.len());
            Some(String::from_utf16_lossy(&buffer[..end]))
        }
    }

    fn subkeys(root: HKEY, path: &str, view: u32) -> Vec<String> {
        let path = wide(path);
        let mut names = Vec::new();
        // SAFETY: The handle is closed below; name buffers are sized for registry limits.
        unsafe {
            let mut key: HKEY = std::ptr::null_mut();
            if RegOpenKeyExW(root, path.as_ptr(), 0, KEY_READ | view, &mut key) != 0 {
                return names;
            }
            for index in 0.. {
                let mut name = [0u16; 256];
                let mut len = name.len() as u32;
                if RegEnumKeyExW(key, index, name.as_mut_ptr(), &mut len, std::ptr::null(),
                    std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut()) != 0 {
                    break;
                }
                names.push(String::from_utf16_lossy(&name[..len as usize]));
            }
            RegCloseKey(key);
        }
        names
    }

    pub(super) fn clues() -> Clues {
        let mut install_dirs = Vec::new();
        for root in [HKEY_LOCAL_MACHINE, HKEY_CURRENT_USER] {
            for (view, flag) in [(KEY_WOW64_64KEY, RRF_SUBKEY_WOW6464KEY), (KEY_WOW64_32KEY, RRF_SUBKEY_WOW6432KEY)] {
                for name in subkeys(root, UNINSTALL, view) {
                    if !name.to_ascii_lowercase().starts_with("cheat engine") {
                        continue;
                    }
                    let key = format!(r"{UNINSTALL}\{name}");
                    if let Some(dir) = string(root, &key, Some("InstallLocation"), flag)
                        .filter(|d| !d.trim().is_empty())
                    {
                        let dir = PathBuf::from(dir.trim());
                        if !install_dirs.contains(&dir) {
                            install_dirs.push(dir);
                        }
                    }
                }
            }
        }
        let association = string(HKEY_CLASSES_ROOT, ".ct", None, 0).and_then(|class| {
            string(HKEY_CLASSES_ROOT, &format!(r"{class}\shell\open\command"), None, 0)
        });
        Clues { install_dirs, association }
    }
}

mod shell {
    use anyhow::{Result, bail};
    use std::ffi::OsString;
    use std::os::windows::ffi::OsStrExt;
    use std::path::Path;
    use std::time::Duration;
    use windows_sys::Win32::Foundation::{
        CloseHandle, ERROR_CANCELLED, GetLastError, HANDLE, WAIT_OBJECT_0, WAIT_TIMEOUT,
    };
    use windows_sys::Win32::System::Threading::{
        GetExitCodeProcess, GetProcessId, WaitForSingleObject,
    };
    use windows_sys::Win32::UI::Shell::{
        SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW,
    };
    use windows_sys::Win32::Foundation::{HWND, LPARAM};
    use windows_sys::core::BOOL;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GW_OWNER, GetWindow, GetWindowThreadProcessId, IsWindowVisible, PostMessageW,
        SW_SHOWNORMAL, WM_CLOSE,
    };

    /// A started tool. Dropping it only closes the handle, never the process.
    pub struct ToolProcess {
        handle: HANDLE,
        pub pid: u32,
    }

    // SAFETY: A process handle can be waited on from any thread.
    unsafe impl Send for ToolProcess {}

    impl ToolProcess {
        /// Exit code once the process has exited, or None after the timeout.
        pub fn wait(&self, timeout: Duration) -> Result<Option<u32>> {
            let ms = timeout.as_millis().min(u32::MAX as u128 - 1) as u32;
            // SAFETY: The handle stays open for the lifetime of self.
            unsafe {
                match WaitForSingleObject(self.handle, ms) {
                    WAIT_OBJECT_0 => {
                        let mut code = 0;
                        if GetExitCodeProcess(self.handle, &mut code) == 0 {
                            bail!("无法读取工具退出码");
                        }
                        Ok(Some(code))
                    }
                    WAIT_TIMEOUT => Ok(None),
                    _ => bail!("无法等待工具进程"),
                }
            }
        }
    }

    impl ToolProcess {
        /// Ask the started process to close the way a user would, by posting `WM_CLOSE`
        /// to its visible top-level windows. Unsaved-changes prompts stay up and the
        /// process is never terminated. Returns how many windows accepted the request.
        pub fn request_close(&self) -> usize {
            struct Search {
                pid: u32,
                posted: usize,
            }
            unsafe extern "system" fn visit(window: HWND, data: LPARAM) -> BOOL {
                // SAFETY: `data` points to the Search below for the duration of EnumWindows.
                let search = unsafe { &mut *(data as *mut Search) };
                let mut pid = 0;
                unsafe {
                    GetWindowThreadProcessId(window, &mut pid);
                    if pid == search.pid
                        && IsWindowVisible(window) != 0
                        && GetWindow(window, GW_OWNER).is_null()
                        && PostMessageW(window, WM_CLOSE, 0, 0) != 0
                    {
                        search.posted += 1;
                    }
                }
                1
            }
            let mut search = Search { pid: self.pid, posted: 0 };
            // SAFETY: The callback only runs during this call.
            unsafe { EnumWindows(Some(visit), &mut search as *mut Search as LPARAM) };
            search.posted
        }
    }

    impl Drop for ToolProcess {
        fn drop(&mut self) {
            // SAFETY: The handle is owned by this value.
            unsafe { CloseHandle(self.handle) };
        }
    }

    fn wide(text: &std::ffi::OsStr) -> Vec<u16> {
        text.encode_wide().chain([0]).collect()
    }

    /// Windows paths cannot contain quotes, so quoting each argument is unambiguous.
    fn parameters(args: &[OsString]) -> Result<Vec<u16>> {
        let mut joined = OsString::new();
        for (i, arg) in args.iter().enumerate() {
            if arg.encode_wide().any(|c| c == u16::from(b'"')) {
                bail!("参数包含引号");
            }
            if i > 0 {
                joined.push(" ");
            }
            joined.push("\"");
            joined.push(arg);
            joined.push("\"");
        }
        Ok(wide(&joined))
    }

    pub(super) fn open(program: &Path, args: &[OsString], cwd: &Path) -> Result<ToolProcess> {
        let file = wide(program.as_os_str());
        let params = parameters(args)?;
        let dir = wide(cwd.as_os_str());
        // SAFETY: All strings outlive the call; the struct is zero-initialised as documented.
        unsafe {
            let mut info: SHELLEXECUTEINFOW = std::mem::zeroed();
            info.cbSize = size_of::<SHELLEXECUTEINFOW>() as u32;
            // No verb: the default open action, never "runas".
            info.fMask = SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC;
            info.lpFile = file.as_ptr();
            info.lpParameters = if args.is_empty() { std::ptr::null() } else { params.as_ptr() };
            info.lpDirectory = dir.as_ptr();
            info.nShow = SW_SHOWNORMAL;
            if ShellExecuteExW(&mut info) == 0 {
                let error = GetLastError();
                if !info.hProcess.is_null() {
                    CloseHandle(info.hProcess);
                }
                if error == ERROR_CANCELLED {
                    bail!("已取消系统授权，未打开工具");
                }
                bail!("无法打开工具（Windows 错误 {error}）");
            }
            if info.hProcess.is_null() {
                bail!("工具已交给其他程序打开，无法确认归属");
            }
            Ok(ToolProcess {
                pid: GetProcessId(info.hProcess),
                handle: info.hProcess,
            })
        }
    }
}
