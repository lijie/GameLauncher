pub mod authors;
pub mod catalog;
mod cheat_sync;
pub mod compatibility;
pub use cheat_sync::{Availability, CheatSync, Conflict};
mod guide_sync;
pub use guide_sync::{GuideChange, GuideSync};
pub use crate::guide::GuideImportMode;
pub mod packages;
mod drive;
pub mod import;
mod sync;
pub mod tools;
pub mod trash;

pub use drive::{DriveSettings, InstallationChoice};
pub use sync::LibrarySync;

use crate::session::{ProcessCreation, process_is_running, unix_ms, worker_event_exists};
use anyhow::{Context, Result, bail};
use image::{ImageFormat, ImageReader};
use rusqlite::{
    Connection, ErrorCode, OptionalExtension, Transaction, TransactionBehavior, params,
};
use serde::{Deserialize, Serialize};
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::time::Duration;
use std::{env, fs};

const BUSY_TIMEOUT: Duration = Duration::from_secs(5);

pub fn data_dir() -> Result<PathBuf> {
    if let Some(directory) = env::var_os("GAME_LAUNCHER_DATA_DIR") {
        return Ok(std::path::absolute(directory)?);
    }
    let local = env::var_os("LOCALAPPDATA").context("LOCALAPPDATA is not set")?;
    Ok(PathBuf::from(local).join("GameLauncherPrototype"))
}

pub struct Library(Connection);

#[derive(Serialize)]
pub struct Game {
    pub id: i64,
    pub title: String,
    pub has_cover: bool,
    pub installed: bool,
}

impl Game {
    fn from_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<Self> {
        Ok(Self {
            id: row.get(0)?,
            title: row.get(1)?,
            has_cover: row.get(2)?,
            installed: row.get(3)?,
        })
    }
}

#[derive(Serialize)]
pub struct GameOverview {
    #[serde(flatten)]
    pub game: Game,
    pub added_unix_ms: Option<u64>,
    pub has_cheats: bool,
    pub liked: bool,
    pub guide_kind: Option<String>,
    pub guide_total_nodes: Option<u32>,
    pub guide_completed_nodes: Option<u32>,
}

#[derive(Serialize)]
#[serde(untagged)]
pub enum EntryDetails {
    Installed(GameDetails),
    Uninstalled {
        title: String,
        has_cover: bool,
        installation: (),
    },
}

#[derive(Serialize)]
pub struct GameDetails {
    pub title: String,
    pub has_cover: bool,
    pub installation: Installation,
    pub save_sync: Option<SaveSync>,
}

#[derive(Serialize)]
pub struct SaveSync {
    pub directory: PathBuf,
    pub last_snapshot_error: Option<String>,
}

#[derive(Deserialize, Serialize)]
pub struct Installation {
    pub executable: PathBuf,
    pub args: Vec<String>,
    pub working_directory: Option<PathBuf>,
    pub save_directory: Option<PathBuf>,
}

#[derive(Deserialize)]
pub struct GameEdit {
    pub title: Option<String>,
    pub executable: Option<PathBuf>,
    pub args: Option<Vec<String>>,
    pub working_directory: Option<DirectoryEdit>,
    pub save_directory: Option<DirectoryEdit>,
    pub cover: Option<CoverEdit>,
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CoverEdit {
    Set(PathBuf),
    #[serde(skip)]
    SetImage(CoverImage),
    Clear,
}

pub struct CoverImage(Vec<u8>);

impl CoverImage {
    pub fn from_bytes(bytes: Vec<u8>) -> Result<Self> {
        validate_cover(&bytes)?;
        Ok(Self(bytes))
    }
}

impl CoverEdit {
    fn into_bytes(self) -> Result<Option<Vec<u8>>> {
        match self {
            Self::Set(path) => read_cover(&path).map(Some),
            Self::SetImage(image) => Ok(Some(image.0)),
            Self::Clear => Ok(None),
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DirectoryEdit {
    Set(PathBuf),
    Clear,
}

impl DirectoryEdit {
    fn validated_path(self, label: &str) -> Result<Option<String>> {
        match self {
            Self::Set(path) => directory_path(path, label).map(Some),
            Self::Clear => Ok(None),
        }
    }
}

#[derive(Serialize)]
pub struct PlaySession {
    id: i64,
    game_pid: u32,
    worker_pid: u32,
    started_unix_ms: u64,
    ended_unix_ms: Option<u64>,
    duration_ms: Option<u64>,
    exit_code: Option<i32>,
    status: PlaySessionStatus,
}

#[derive(Serialize)]
#[serde(rename_all = "snake_case")]
enum PlaySessionStatus {
    Active,
    Completed,
    Interrupted,
}

#[derive(Serialize)]
pub struct PlayStats {
    pub first_played_unix_ms: Option<u64>,
    pub last_played_unix_ms: Option<u64>,
    pub total_played_ms: u64,
}

impl Library {
    pub(crate) fn screenshot_directory_name(&self, id: i64) -> Result<String> {
        let entry = self.shared_entry_id(id)?;
        let title: String = self.0.query_row("SELECT title FROM games WHERE id = ?1", [id], |r| r.get(0))?;
        let clean: String = title.chars().take(64).map(|c| {
            if c.is_control() || r#"<>:"/\|?*"#.contains(c) { '_' } else { c }
        }).collect();
        // Local only. Keep the first name even if a later sync changes the title.
        self.0.execute_batch("CREATE TABLE IF NOT EXISTS screenshot_folders (
            entry_id TEXT PRIMARY KEY, name TEXT NOT NULL UNIQUE COLLATE NOCASE)")?;
        for length in [8, 32] {
            let suffix = entry.get(..length).context("无效游戏条目 ID")?;
            anyhow::ensure!(suffix.bytes().all(|b| b.is_ascii_hexdigit()), "无效游戏条目 ID");
            let name = format!("{}_{}", clean.trim_matches([' ', '.']), suffix);
            self.0.execute("INSERT OR IGNORE INTO screenshot_folders VALUES (?1, ?2)", [&entry, &name])?;
            if let Some(saved) = self.0.query_row("SELECT name FROM screenshot_folders WHERE entry_id = ?1",
                [&entry], |r| r.get(0)).optional()? {
                return Ok(saved);
            }
        }
        anyhow::bail!("截图目录名称冲突")
    }

    pub fn open(directory: &Path) -> Result<Self> {
        fs::create_dir_all(directory)?;
        let mut connection = Connection::open(directory.join("library.sqlite3"))?;
        connection.busy_timeout(BUSY_TIMEOUT)?;
        connection.execute_batch(
            "PRAGMA journal_mode = WAL;
             PRAGMA synchronous = FULL;
             PRAGMA foreign_keys = ON;
             CREATE TABLE IF NOT EXISTS games (
                 id INTEGER PRIMARY KEY,
                 title TEXT NOT NULL,
                 cover BLOB
             );
             CREATE TABLE IF NOT EXISTS installations (
                 game_id INTEGER PRIMARY KEY REFERENCES games(id),
                 executable TEXT NOT NULL,
                 args TEXT NOT NULL,
                 working_directory TEXT
             );
             CREATE TABLE IF NOT EXISTS play_sessions (
                 id INTEGER PRIMARY KEY,
                 game_id INTEGER NOT NULL REFERENCES games(id),
                 game_pid INTEGER NOT NULL,
                 worker_pid INTEGER NOT NULL,
                 started_unix_ms INTEGER NOT NULL,
                 ended_unix_ms INTEGER,
                 duration_ms INTEGER,
                 exit_code INTEGER
             );
             CREATE UNIQUE INDEX IF NOT EXISTS one_active_session
             ON play_sessions(game_id) WHERE ended_unix_ms IS NULL;
             CREATE INDEX IF NOT EXISTS recorded_sessions_by_game
             ON play_sessions(game_id, id DESC) WHERE ended_unix_ms IS NOT NULL;",
        )?;
        if connection.pragma_query_value(None, "user_version", |row| row.get::<_, u32>(0))? < 21 {
            let migration = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
            // Another entry point may have migrated while this connection waited for the lock.
            let version: u32 =
                migration.pragma_query_value(None, "user_version", |row| row.get(0))?;
            if version == 0 {
                migration.execute_batch(
                    "ALTER TABLE play_sessions ADD COLUMN worker_token TEXT;
                     ALTER TABLE play_sessions ADD COLUMN game_created_at INTEGER;
                     ALTER TABLE play_sessions ADD COLUMN checkpoint_unix_ms INTEGER;
                     ALTER TABLE play_sessions ADD COLUMN interrupted INTEGER NOT NULL DEFAULT 0;
                     PRAGMA user_version = 1;",
                )?;
            }
            if version < 2 {
                migration.execute_batch(
                    "ALTER TABLE games ADD COLUMN archived INTEGER NOT NULL DEFAULT 0;
                     PRAGMA user_version = 2;",
                )?;
            }
            if version < 3 {
                migration.execute_batch(
                    "ALTER TABLE installations ADD COLUMN save_directory TEXT;
                     PRAGMA user_version = 3;",
                )?;
            }
            if version < 5 {
                migration.execute_batch(
                    "CREATE TABLE save_sync (
                         game_id INTEGER PRIMARY KEY REFERENCES games(id),
                         directory TEXT NOT NULL,
                         last_snapshot_error TEXT
                     );
                     PRAGMA user_version = 5;",
                )?;
            }
            if version < 6 {
                drive::migrate(&migration)?;
            }
            if version < 7 {
                migration.execute_batch(
                    "ALTER TABLE games ADD COLUMN added_unix_ms INTEGER;
                     PRAGMA user_version = 7;",
                )?;
            }
            if version < 8 {
                catalog::migrate(&migration)?;
            }
            if version < 9 {
                migration.execute_batch(
                    "CREATE TABLE cheat_objects (id TEXT PRIMARY KEY NOT NULL, bytes BLOB NOT NULL);
                     PRAGMA user_version = 9;",
                )?;
            }
            if version < 10 {
                migration.execute_batch(
                    "CREATE TABLE local_cheat_trust (
                         fingerprint TEXT PRIMARY KEY NOT NULL
                     );
                     PRAGMA user_version = 10;",
                )?;
            }
            if version < 11 {
                tools::migrate(&migration)?;
            }
            if version < 12 {
                tools::migrate_runs(&migration)?;
            }
            if version < 13 {
                tools::migrate_launch(&migration)?;
            }
            if version < 14 {
                cheat_sync::migrate(&migration)?;
            }
            if version < 15 {
                cheat_sync::migrate_merge(&migration)?;
            }
            if version < 16 {
                compatibility::migrate(&migration)?;
            }
            if version < 17 {
                authors::migrate(&migration)?;
            }
            if version < 18 {
                trash::migrate(&migration)?;
            }
            if version < 19 {
                let has_column = |name: &str| -> Result<bool> {
                    Ok(migration
                        .prepare(
                            "SELECT 1 FROM pragma_table_info('play_sessions') WHERE name = ?1",
                        )?
                        .exists([name])?)
                };
                if !has_column("session_id")? {
                    migration.execute("ALTER TABLE play_sessions ADD COLUMN session_id TEXT", [])?;
                }
                if !has_column("sort_rank")? {
                    migration.execute("ALTER TABLE play_sessions ADD COLUMN sort_rank REAL", [])?;
                }
                migration.execute_batch(
                    "UPDATE play_sessions
                     SET session_id = lower(hex(randomblob(16))) WHERE session_id IS NULL;
                     UPDATE play_sessions SET sort_rank = CAST(id AS REAL) WHERE sort_rank IS NULL;
                     CREATE UNIQUE INDEX IF NOT EXISTS one_session_per_id
                     ON play_sessions(session_id) WHERE session_id IS NOT NULL;
                     PRAGMA user_version = 19;",
                )?;
            }
            if version < 20 {
                guide_sync::migrate(&migration)?;
            }
            if version < 21 {
                let has_liked: bool = migration
                    .prepare("SELECT 1 FROM pragma_table_info('games') WHERE name = 'liked'")?
                    .exists([])?;
                if !has_liked {
                    migration.execute(
                        "ALTER TABLE games ADD COLUMN liked INTEGER NOT NULL DEFAULT 0",
                        [],
                    )?;
                }
                let has_revisions: bool = migration.query_row(
                    "SELECT EXISTS(SELECT 1 FROM sqlite_schema WHERE type = 'table' AND name = 'entry_revisions')",
                    [],
                    |row| row.get(0),
                )?;
                if has_revisions {
                    migration.execute_batch(
                        "DROP TRIGGER IF EXISTS track_entry_edit;
                         CREATE TRIGGER track_entry_edit AFTER UPDATE OF title, cover, archived, liked ON games
                         WHEN new.title IS NOT old.title OR new.cover IS NOT old.cover OR new.archived IS NOT old.archived OR new.liked IS NOT old.liked
                         BEGIN
                             UPDATE entry_revisions
                             SET revision = revision + 1, change_id = lower(hex(randomblob(16)))
                             WHERE game_id = new.id;
                         END;",
                    )?;
                }
                migration.execute_batch("PRAGMA user_version = 21;")?;
            }
            migration.commit()?;
        }
        sync::migrate(&mut connection)?;
        let library = Self(connection);
        library.recover_interrupted_sessions()?;
        Ok(library)
    }

    pub fn add(
        &mut self,
        title: String,
        installation: Installation,
        cover_path: Option<&Path>,
    ) -> Result<Game> {
        self.add_with_cover(
            title,
            installation,
            cover_path.map(|path| CoverEdit::Set(path.into())),
        )
    }

    pub fn add_with_cover(
        &mut self,
        title: String,
        installation: Installation,
        cover: Option<CoverEdit>,
    ) -> Result<Game> {
        let title = game_title(&title)?;
        let executable = executable_path(installation.executable)?;
        let working_directory = installation
            .working_directory
            .map(|path| directory_path(path, "Working directory"))
            .transpose()?;
        let save_directory = installation
            .save_directory
            .map(|path| directory_path(path, "Save directory"))
            .transpose()?;
        let cover = cover.map(CoverEdit::into_bytes).transpose()?.flatten();
        let transaction = self.0.transaction()?;
        transaction.execute(
            "INSERT INTO games (title, cover, added_unix_ms) VALUES (?1, ?2, ?3)",
            params![title, cover, unix_ms()?],
        )?;
        let id = transaction.last_insert_rowid();
        transaction.execute(
            "INSERT INTO installations (game_id, executable, args, working_directory, save_directory)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![
                id,
                executable,
                serde_json::to_string(&installation.args)?,
                working_directory,
                save_directory,
            ],
        )?;
        transaction.commit()?;
        self.sync_configured_entries().ok();
        Ok(Game {
            id,
            title: title.to_owned(),
            has_cover: cover.is_some(),
            installed: true,
        })
    }

    pub fn edit(&mut self, id: i64, edit: GameEdit) -> Result<Game> {
        let title = edit.title.as_deref().map(game_title).transpose()?;
        let executable = edit.executable.map(executable_path).transpose()?;
        let args = edit.args.as_ref().map(serde_json::to_string).transpose()?;
        let working_directory = edit
            .working_directory
            .map(|change| change.validated_path("Working directory"))
            .transpose()?;
        let save_directory = edit
            .save_directory
            .map(|change| change.validated_path("Save directory"))
            .transpose()?;
        let cover = edit.cover.map(CoverEdit::into_bytes).transpose()?;
        let transaction = self.0.transaction()?;
        let mut game = transaction
            .query_row(
                "UPDATE games SET title = COALESCE(?2, title),
                                  cover = CASE WHEN ?3 THEN ?4 ELSE cover END
                 WHERE id = ?1
                 RETURNING id, title, cover IS NOT NULL,
                     EXISTS(SELECT 1 FROM installations WHERE game_id = games.id)",
                params![id, title, cover.is_some(), cover.flatten()],
                Game::from_row,
            )
            .optional()?
            .with_context(|| format!("No game entry for ID {id}"))?;
        if executable.is_some()
            || args.is_some()
            || working_directory.is_some()
            || save_directory.is_some()
        {
            if !game.installed {
                let executable = executable.context("请先为游戏条目选择本机安装")?;
                transaction.execute(
                    "INSERT INTO installations
                         (game_id, executable, args, working_directory, save_directory)
                     VALUES (?1, ?2, ?3, ?4, ?5)",
                    params![
                        id,
                        executable,
                        args.as_deref().unwrap_or("[]"),
                        working_directory.flatten(),
                        save_directory.flatten(),
                    ],
                )?;
                game.installed = true;
            } else {
                transaction.execute(
                    "UPDATE installations
                 SET executable = COALESCE(?2, executable),
                     args = COALESCE(?3, args),
                     working_directory = CASE WHEN ?4 THEN ?5 ELSE working_directory END,
                     save_directory = CASE WHEN ?6 THEN ?7 ELSE save_directory END
                 WHERE game_id = ?1",
                    params![
                        id,
                        executable,
                        args,
                        working_directory.is_some(),
                        working_directory.flatten(),
                        save_directory.is_some(),
                        save_directory.flatten(),
                    ],
                )?;
            }
        }
        transaction.commit()?;
        self.sync_configured_entries().ok();
        Ok(game)
    }

    pub fn games(&self) -> Result<Vec<Game>> {
        self.games_with_archive_status(false)
    }

    pub fn games_with_archive_status(&self, archived: bool) -> Result<Vec<Game>> {
        self.browse(archived, false)
    }

    pub fn browse(&self, archived: bool, recent: bool) -> Result<Vec<Game>> {
        // Use the same last recorded session as play_stats when reading the start time.
        let mut query = self.0.prepare(
            "SELECT games.id, title, cover IS NOT NULL, installations.game_id IS NOT NULL
             FROM games LEFT JOIN installations ON installations.game_id = games.id
             WHERE archived = ?1 AND games.id NOT IN (SELECT source_id FROM entry_links)
             ORDER BY CASE WHEN ?2 THEN (
                 SELECT started_unix_ms FROM play_sessions
                 WHERE game_id = games.id AND ended_unix_ms IS NOT NULL
                 ORDER BY COALESCE(sort_rank, CAST(id AS REAL)) DESC LIMIT 1
             ) END DESC, title COLLATE NOCASE, games.id",
        )?;
        let rows = query.query_map([archived, recent], Game::from_row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn browse_overview(&self, archived: bool) -> Result<Vec<GameOverview>> {
        self.recover_interrupted_sessions()?;
        let mut query = self.0.prepare(
            "SELECT games.id, games.title, cover IS NOT NULL, installations.game_id IS NOT NULL,
                    added_unix_ms,
                    EXISTS (
                        SELECT 1 FROM cheat_resources
                        WHERE cheat_resources.entry_id = entry_revisions.entry_id
                          AND cheat_resources.deleted = 0
                    ),
                    games.liked,
                    guide_summaries.guide_kind,
                    CASE WHEN guide_summaries.guide_kind = 'walkthrough' THEN guide_summaries.total_nodes END,
                    CASE WHEN guide_summaries.guide_kind = 'walkthrough' THEN guide_summaries.completed_nodes END
             FROM games
             LEFT JOIN installations ON installations.game_id = games.id
             LEFT JOIN entry_revisions ON entry_revisions.game_id = games.id
             LEFT JOIN guide_summaries
               ON guide_summaries.entry_id = entry_revisions.entry_id
              AND guide_summaries.deleted = 0
              AND guide_summaries.guide_rev > 0
             WHERE archived = ?1 AND games.id NOT IN (SELECT source_id FROM entry_links)
             ORDER BY MAX(COALESCE(added_unix_ms, -1), COALESCE((
                 SELECT started_unix_ms FROM play_sessions
                 WHERE game_id = games.id AND ended_unix_ms IS NOT NULL
                 ORDER BY COALESCE(sort_rank, CAST(id AS REAL)) DESC LIMIT 1
             ), -1)) DESC, games.title COLLATE NOCASE, games.id",
        )?;
        let rows = query.query_map([archived], |row| {
            Ok(GameOverview {
                game: Game::from_row(row)?,
                added_unix_ms: row.get(4)?,
                has_cheats: row.get(5)?,
                liked: row.get(6)?,
                guide_kind: row.get(7)?,
                guide_total_nodes: row.get(8)?,
                guide_completed_nodes: row.get(9)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn set_liked(&mut self, id: i64, liked: bool) -> Result<()> {
        let updated = self.0.execute(
            "UPDATE games SET liked = ?2 WHERE id = ?1",
            params![id, liked],
        )?;
        if updated == 0 {
            bail!("No game entry for ID {id}");
        }
        self.sync_configured_entries().ok();
        Ok(())
    }

    pub fn set_archived(&mut self, id: i64, archived: bool) -> Result<()> {
        let updated = self.0.execute(
            "UPDATE games SET archived = ?2 WHERE id = ?1",
            params![id, archived],
        )?;
        if updated == 0 {
            bail!("No game entry for ID {id}");
        }
        self.sync_configured_entries().ok();
        Ok(())
    }

    pub fn entry_details(&self, id: i64) -> Result<EntryDetails> {
        let game = self
            .0
            .query_row(
                "SELECT games.id, title, cover IS NOT NULL, installations.game_id IS NOT NULL
             FROM games LEFT JOIN installations ON installations.game_id = games.id
             WHERE games.id = ?1",
                [id],
                Game::from_row,
            )
            .optional()?
            .with_context(|| format!("No game entry for ID {id}"))?;
        if game.installed {
            Ok(EntryDetails::Installed(self.game_details(id)?))
        } else {
            Ok(EntryDetails::Uninstalled {
                title: game.title,
                has_cover: game.has_cover,
                installation: (),
            })
        }
    }

    pub fn game_details(&self, id: i64) -> Result<GameDetails> {
        game_details(&self.0, id)
    }

    pub(crate) fn set_save_sync(&self, id: i64, folder: Option<PathBuf>) -> Result<()> {
        self.game_details(id)?;
        if let Some(folder) = folder {
            let folder = directory_path(folder, "Cloud save folder")?;
            self.0.execute(
                "INSERT INTO save_sync (game_id, directory) VALUES (?1, ?2)
                 ON CONFLICT (game_id) DO UPDATE SET directory = excluded.directory,
                                                    last_snapshot_error = NULL",
                params![id, folder],
            )?;
        } else {
            self.0
                .execute("DELETE FROM save_sync WHERE game_id = ?1", [id])?;
        }
        Ok(())
    }

    pub(crate) fn record_snapshot_error(&self, id: i64, error: Option<String>) -> Result<()> {
        self.0.execute(
            "UPDATE save_sync SET last_snapshot_error = ?2 WHERE game_id = ?1",
            params![id, error],
        )?;
        Ok(())
    }

    pub(crate) fn ensure_game_idle(&self, id: i64) -> Result<()> {
        ensure_game_idle(&self.0, id)
    }

    /// The active session of a running game, with a handle to the very game process
    /// when it can be confirmed. Tools opened now belong to this session.
    pub(crate) fn running_game(
        &self,
        id: i64,
    ) -> Result<Option<(i64, Option<std::os::windows::io::OwnedHandle>)>> {
        self.recover_interrupted_sessions()?;
        let active: Option<(i64, u32, Option<u64>)> = self
            .0
            .query_row(
                "SELECT id, game_pid, game_created_at FROM play_sessions
                 WHERE game_id = ?1 AND ended_unix_ms IS NULL",
                [id],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .optional()?;
        let Some((session, pid, created_at)) = active else {
            return Ok(None);
        };
        let game = match created_at {
            Some(created_at) => crate::session::open_process(pid, created_at)?,
            None => None,
        };
        Ok(Some((session, game)))
    }

    pub fn cover(&self, id: i64) -> Result<Option<Vec<u8>>> {
        Ok(self
            .0
            .query_row("SELECT cover FROM games WHERE id = ?1", [id], |row| {
                row.get(0)
            })
            .optional()?
            .flatten())
    }

    pub(crate) fn prepare_session(&mut self, id: i64) -> Result<PendingSession<'_>> {
        // Keep the write lock from the active-session check through process start and confirmation.
        let transaction = self
            .0
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let game = game_details(&transaction, id)?;
        ensure_game_idle(&transaction, id)?;
        let worker_token =
            transaction.query_row("SELECT lower(hex(randomblob(16)))", [], |row| row.get(0))?;
        Ok(PendingSession {
            transaction,
            game_id: id,
            details: game,
            worker_token,
        })
    }

    pub(crate) fn finish_session(
        &mut self,
        id: i64,
        ended_unix_ms: u64,
        duration_ms: u64,
        exit_code: Option<i32>,
    ) -> Result<()> {
        let finish = || {
            self.0.execute(
                "UPDATE play_sessions SET ended_unix_ms = ?1, duration_ms = ?2, exit_code = ?3
                 WHERE id = ?4 AND ended_unix_ms IS NULL",
                params![ended_unix_ms, duration_ms, exit_code, id],
            )
        };
        // A simultaneous game launch can hold the write lock through process creation.
        match finish() {
            Err(rusqlite::Error::SqliteFailure(error, _))
                if error.code == ErrorCode::DatabaseBusy =>
            {
                finish()?;
            }
            result => {
                result?;
            }
        }
        // A finished session is immutable, so publish it right away when Drive is configured.
        self.sync_configured_entries().ok();
        Ok(())
    }

    pub(crate) fn checkpoint_session(
        &self,
        id: i64,
        checkpoint_unix_ms: u64,
        duration_ms: u64,
    ) -> Result<()> {
        // A checkpoint must not wait behind another writer while the game can exit.
        self.0.busy_timeout(Duration::ZERO)?;
        let checkpoint = self.0.execute(
            "UPDATE play_sessions SET checkpoint_unix_ms = ?1, duration_ms = ?2
             WHERE id = ?3 AND ended_unix_ms IS NULL",
            params![checkpoint_unix_ms, duration_ms, id],
        );
        self.0.busy_timeout(BUSY_TIMEOUT)?;
        match checkpoint {
            // A contended checkpoint can be skipped. The next one includes all prior awake time.
            Err(rusqlite::Error::SqliteFailure(error, _))
                if error.code == ErrorCode::DatabaseBusy =>
            {
                Ok(())
            }
            result => {
                result?;
                Ok(())
            }
        }
    }

    fn recover_interrupted_sessions(&self) -> Result<()> {
        struct ActiveSession {
            id: i64,
            worker_pid: u32,
            worker_token: Option<String>,
            game_pid: u32,
            game_created_at: Option<u64>,
            started_unix_ms: u64,
        }
        let active = {
            let mut query = self.0.prepare(
                "SELECT id, worker_pid, worker_token, game_pid, game_created_at, started_unix_ms
                 FROM play_sessions WHERE ended_unix_ms IS NULL",
            )?;
            query
                .query_map([], |row| {
                    Ok(ActiveSession {
                        id: row.get(0)?,
                        worker_pid: row.get(1)?,
                        worker_token: row.get(2)?,
                        game_pid: row.get(3)?,
                        game_created_at: row.get(4)?,
                        started_unix_ms: row.get(5)?,
                    })
                })?
                .collect::<rusqlite::Result<Vec<_>>>()?
        };
        for session in active {
            let worker_running = match session.worker_token {
                Some(token) => worker_event_exists(&token)?,
                None => process_is_running(
                    session.worker_pid,
                    ProcessCreation::NoLaterThanUnixMs(session.started_unix_ms),
                )?,
            };
            if worker_running {
                continue;
            }
            // Keep the duplicate-launch guard if the game survived the loss of its worker.
            if let Some(created_at) = session.game_created_at
                && process_is_running(session.game_pid, ProcessCreation::Exact(created_at))?
            {
                continue;
            }
            self.0.execute(
                "UPDATE play_sessions
                 SET ended_unix_ms = COALESCE(checkpoint_unix_ms, started_unix_ms),
                     duration_ms = COALESCE(duration_ms, 0), interrupted = 1
                 WHERE id = ?1 AND ended_unix_ms IS NULL",
                [session.id],
            )?;
        }
        Ok(())
    }

    pub fn play_stats(&self, id: i64) -> Result<PlayStats> {
        self.recover_interrupted_sessions()?;
        // Recording order ranks local sessions across wall-clock adjustments; sessions
        // received from other devices are placed by their start time when imported.
        self.0
            .query_row(
                "WITH ranked AS (
                     SELECT started_unix_ms, duration_ms,
                            COALESCE(sort_rank, CAST(id AS REAL)) AS rank
                     FROM play_sessions
                     WHERE game_id = ?1 AND ended_unix_ms IS NOT NULL
                 ), recorded AS (
                     SELECT MIN(rank) AS first_rank, MAX(rank) AS last_rank,
                            COALESCE(SUM(duration_ms), 0) AS total_played_ms
                     FROM ranked
                 )
                 SELECT (SELECT started_unix_ms FROM ranked
                         WHERE rank = recorded.first_rank LIMIT 1),
                        (SELECT started_unix_ms FROM ranked
                         WHERE rank = recorded.last_rank LIMIT 1),
                        recorded.total_played_ms
                 FROM games
                 CROSS JOIN recorded
                 WHERE games.id = ?1",
                [id],
                |row| {
                    Ok(PlayStats {
                        first_played_unix_ms: row.get(0)?,
                        last_played_unix_ms: row.get(1)?,
                        total_played_ms: row.get(2)?,
                    })
                },
            )
            .optional()?
            .with_context(|| format!("No game entry for ID {id}"))
    }

    pub fn sessions(&self, id: i64) -> Result<Vec<PlaySession>> {
        self.recover_interrupted_sessions()?;
        let mut query = self.0.prepare(
            "SELECT id, game_pid, worker_pid, started_unix_ms, ended_unix_ms, duration_ms, exit_code,
                    interrupted
             FROM play_sessions WHERE game_id = ?1
             ORDER BY COALESCE(sort_rank, CAST(id AS REAL)) DESC, id DESC",
        )?;
        let rows = query.query_map([id], |row| {
            let ended_unix_ms: Option<u64> = row.get(4)?;
            let status = if row.get::<_, bool>(7)? {
                PlaySessionStatus::Interrupted
            } else if ended_unix_ms.is_some() {
                PlaySessionStatus::Completed
            } else {
                PlaySessionStatus::Active
            };
            Ok(PlaySession {
                id: row.get(0)?,
                game_pid: row.get(1)?,
                worker_pid: row.get(2)?,
                started_unix_ms: row.get(3)?,
                ended_unix_ms,
                duration_ms: row.get(5)?,
                exit_code: row.get(6)?,
                status,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }
}

fn ensure_game_idle(connection: &Connection, id: i64) -> Result<()> {
    let active: bool = connection.query_row(
        "SELECT EXISTS(SELECT 1 FROM play_sessions WHERE game_id = ?1 AND ended_unix_ms IS NULL)",
        [id],
        |row| row.get(0),
    )?;
    if active {
        bail!("游戏正在运行");
    }
    Ok(())
}

fn game_details(connection: &Connection, id: i64) -> Result<GameDetails> {
    connection
        .query_row(
            "SELECT title, cover IS NOT NULL, executable, args, working_directory, save_directory,
                    save_sync.directory, last_snapshot_error
             FROM games JOIN installations ON games.id = installations.game_id
             LEFT JOIN save_sync ON games.id = save_sync.game_id
             WHERE games.id = ?1",
            [id],
            |row| {
                let arguments: String = row.get(3)?;
                let args = serde_json::from_str(&arguments).map_err(|error| {
                    rusqlite::Error::FromSqlConversionFailure(
                        3,
                        rusqlite::types::Type::Text,
                        Box::new(error),
                    )
                })?;
                let sync_directory: Option<String> = row.get(6)?;
                let last_snapshot_error = row.get(7)?;
                Ok(GameDetails {
                    title: row.get(0)?,
                    has_cover: row.get(1)?,
                    save_sync: sync_directory.map(|directory| SaveSync {
                        directory: PathBuf::from(directory),
                        last_snapshot_error,
                    }),
                    installation: Installation {
                        executable: PathBuf::from(row.get::<_, String>(2)?),
                        args,
                        working_directory: row.get::<_, Option<String>>(4)?.map(PathBuf::from),
                        save_directory: row.get::<_, Option<String>>(5)?.map(PathBuf::from),
                    },
                })
            },
        )
        .optional()?
        .with_context(|| format!("No local installation for game {id}"))
}

pub fn cover_content_type(bytes: &[u8]) -> Option<&'static str> {
    cover_format(bytes).map(|format| format.to_mime_type())
}

fn cover_format(bytes: &[u8]) -> Option<ImageFormat> {
    image::guess_format(bytes)
        .ok()
        .filter(|format| matches!(format, ImageFormat::Jpeg | ImageFormat::Png))
}

fn read_cover(path: &Path) -> Result<Vec<u8>> {
    let bytes = fs::read(path).with_context(|| format!("无法读取封面 {}", path.display()))?;
    validate_cover(&bytes).with_context(|| format!("无法解码封面 {}", path.display()))?;
    Ok(bytes)
}

fn validate_cover(bytes: &[u8]) -> Result<()> {
    let format = cover_format(bytes).context("请选择 JPEG 或 PNG 封面")?;
    ImageReader::with_format(Cursor::new(bytes), format).decode()?;
    Ok(())
}

fn game_title(title: &str) -> Result<&str> {
    let title = title.trim();
    if title.is_empty() {
        bail!("Game title cannot be empty");
    }
    Ok(title)
}

fn executable_path(path: PathBuf) -> Result<String> {
    let path = std::path::absolute(path)?;
    if !path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("exe"))
    {
        bail!("Choose a game executable (.exe)");
    }
    if fs::metadata(&path).is_ok_and(|metadata| !metadata.is_file()) {
        bail!("Game executable must be a file");
    }
    path.into_os_string()
        .into_string()
        .map_err(|_| anyhow::anyhow!("Executable path contains invalid Unicode"))
}

fn directory_path(path: PathBuf, label: &str) -> Result<String> {
    let path = std::path::absolute(path)?;
    if fs::metadata(&path).is_ok_and(|metadata| !metadata.is_dir()) {
        bail!("{label} must be a folder");
    }
    path.into_os_string()
        .into_string()
        .map_err(|_| anyhow::anyhow!("{label} contains invalid Unicode"))
}

pub(crate) struct PendingSession<'a> {
    transaction: Transaction<'a>,
    game_id: i64,
    pub(crate) details: GameDetails,
    pub(crate) worker_token: String,
}

impl PendingSession<'_> {
    pub(crate) fn confirm(
        self,
        started_unix_ms: u64,
        game_pid: u32,
        worker_pid: u32,
        game_created_at: u64,
    ) -> Result<(i64, GameDetails)> {
        self.transaction.execute(
            "INSERT INTO play_sessions
                 (game_id, started_unix_ms, game_pid, worker_pid, worker_token, game_created_at,
                  session_id, sort_rank)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, lower(hex(randomblob(16))),
                     (SELECT COALESCE(MAX(COALESCE(sort_rank, CAST(id AS REAL))), 0) + 1
                      FROM play_sessions))",
            params![
                self.game_id,
                started_unix_ms,
                game_pid,
                worker_pid,
                self.worker_token,
                game_created_at
            ],
        )?;
        let session_id = self.transaction.last_insert_rowid();
        self.transaction.commit()?;
        Ok((session_id, self.details))
    }
}

#[cfg(test)]
mod tests {
    use super::Library;

    #[test]
    fn overview_orders_games_by_addition_or_latest_recorded_play() {
        let directory = tempfile::tempdir().unwrap();
        let library = Library::open(directory.path()).unwrap();
        library
            .0
            .execute_batch(
                "INSERT INTO games (id, title, added_unix_ms) VALUES
                     (1, 'Old played game', NULL),
                     (2, 'New game', 300),
                     (3, 'Recently played game', 100),
                     (4, 'Zulu legacy game', NULL),
                     (5, 'Alpha legacy game', NULL),
                     (6, 'Also new game', 300);
                 INSERT INTO play_sessions
                     (game_id, game_pid, worker_pid, started_unix_ms, ended_unix_ms, duration_ms)
                 VALUES (1, 1, 1, 200, 250, 50), (3, 1, 1, 400, 450, 50);",
            )
            .unwrap();

        let entries = library.browse_overview(false).unwrap();
        let ids: Vec<_> = entries.iter().map(|entry| entry.game.id).collect();
        assert_eq!(ids, [3, 6, 2, 1, 5, 4]);
        assert_eq!(entries[3].added_unix_ms, None);
    }

    #[test]
    fn browse_overview_reports_has_cheats_for_active_linked_resources_only() {
        let dir = tempfile::tempdir().unwrap();
        let library = Library::open(dir.path()).unwrap();
        library
            .0
            .execute_batch(
                "INSERT INTO games (id, title) VALUES
                     (1, 'No Cheats'),
                     (2, 'Active Cheat'),
                     (3, 'Deleted Cheat Only'),
                     (4, 'Missing Revision');
                 DELETE FROM entry_revisions WHERE game_id = 4;
                 INSERT INTO cheat_resources (id, entry_id, metadata, deleted) VALUES
                     ('r-active', (SELECT entry_id FROM entry_revisions WHERE game_id = 2), '{}', 0),
                     ('r-deleted', (SELECT entry_id FROM entry_revisions WHERE game_id = 3), '{}', 1),
                     ('r-unlinked', NULL, '{}', 0);",
            )
            .unwrap();

        let entries = library.browse_overview(false).unwrap();
        let by_id: std::collections::BTreeMap<_, _> = entries
            .iter()
            .map(|entry| (entry.game.id, entry.has_cheats))
            .collect();
        assert_eq!(by_id.get(&1), Some(&false));
        assert_eq!(by_id.get(&2), Some(&true));
        assert_eq!(by_id.get(&3), Some(&false));
        assert_eq!(by_id.get(&4), Some(&false));
    }

    #[test]
    fn set_liked_toggles_flag_updates_overview_and_rejects_missing_id() {
        let dir = tempfile::tempdir().unwrap();
        let mut library = Library::open(dir.path()).unwrap();
        library
            .0
            .execute("INSERT INTO games (id, title) VALUES (1, 'Favorite Candidate')", [])
            .unwrap();

        assert!(!library.browse_overview(false).unwrap()[0].liked);

        library.set_liked(1, true).unwrap();
        assert!(library.browse_overview(false).unwrap()[0].liked);

        library.set_liked(1, false).unwrap();
        assert!(!library.browse_overview(false).unwrap()[0].liked);

        let err = library.set_liked(999, true).unwrap_err();
        assert!(err.to_string().contains("No game entry for ID 999"));
    }

    #[test]
    fn upgrade_from_v20_adds_liked_column_updates_trigger_and_is_idempotent() {
        let dir = tempfile::tempdir().unwrap();
        let library = Library::open(dir.path()).unwrap();
        library
            .0
            .execute("INSERT INTO games (id, title) VALUES (1, 'Legacy Title')", [])
            .unwrap();
        let initial_rev: i64 = library
            .0
            .query_row("SELECT revision FROM entry_revisions WHERE game_id = 1", [], |r| r.get(0))
            .unwrap();
        assert_eq!(initial_rev, 1);

        // Roll back to the real v20 schema state: no `liked` column, old 3-column trigger.
        library
            .0
            .execute_batch(
                "DROP TRIGGER IF EXISTS track_entry_edit;
                 CREATE TRIGGER track_entry_edit AFTER UPDATE OF title, cover, archived ON games
                 WHEN new.title IS NOT old.title OR new.cover IS NOT old.cover OR new.archived IS NOT old.archived
                 BEGIN
                     UPDATE entry_revisions
                     SET revision = revision + 1, change_id = lower(hex(randomblob(16)))
                     WHERE game_id = new.id;
                 END;
                 ALTER TABLE games DROP COLUMN liked;
                 PRAGMA user_version = 20;",
            )
            .unwrap();
        drop(library);

        // Re-opening upgrades v20 -> v21 and updates `track_entry_edit` to watch `liked`.
        let mut library = Library::open(dir.path()).unwrap();
        let version: u32 = library
            .0
            .pragma_query_value(None, "user_version", |r| r.get(0))
            .unwrap();
        assert_eq!(version, 21);
        assert!(!library.browse_overview(false).unwrap()[0].liked);

        library.set_liked(1, true).unwrap();
        assert!(library.browse_overview(false).unwrap()[0].liked);
        let rev_after_like: i64 = library
            .0
            .query_row("SELECT revision FROM entry_revisions WHERE game_id = 1", [], |r| r.get(0))
            .unwrap();
        assert_eq!(rev_after_like, initial_rev + 1);

        // Setting the same value again must not bump revision.
        library.set_liked(1, true).unwrap();
        let rev_after_noop: i64 = library
            .0
            .query_row("SELECT revision FROM entry_revisions WHERE game_id = 1", [], |r| r.get(0))
            .unwrap();
        assert_eq!(rev_after_noop, rev_after_like);

        // Rolling back user_version while keeping `liked` column must migrate idempotently.
        library.0.execute_batch("PRAGMA user_version = 20;").unwrap();
        drop(library);
        let library = Library::open(dir.path()).unwrap();
        assert!(library.browse_overview(false).unwrap()[0].liked);
        let version_after_rerun: u32 = library
            .0
            .pragma_query_value(None, "user_version", |r| r.get(0))
            .unwrap();
        assert_eq!(version_after_rerun, 21);
    }
}
