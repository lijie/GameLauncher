mod sync;

pub use sync::LibrarySync;

use crate::session::{ProcessCreation, process_is_running, worker_event_exists};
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
    pub drive_sync: DriveSync,
}

#[derive(Debug, PartialEq, Serialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum DriveSync {
    Disabled,
    Pending,
    Linked { folder_id: String },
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
    Clear,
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
        if connection.pragma_query_value(None, "user_version", |row| row.get::<_, u32>(0))? < 4 {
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
            if version < 4 {
                migration.execute_batch(
                    "CREATE TABLE drive_save_links (
                         game_id INTEGER PRIMARY KEY REFERENCES games(id),
                         folder_id TEXT,
                         pending_folder_id TEXT,
                         pending_account_id TEXT
                     );
                     CREATE TABLE drive_roots (
                         account_id TEXT PRIMARY KEY,
                         folder_id TEXT NOT NULL
                     );
                     PRAGMA user_version = 4;",
                )?;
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
        let cover = cover_path.map(read_cover).transpose()?;
        let transaction = self.0.transaction()?;
        transaction.execute(
            "INSERT INTO games (title, cover) VALUES (?1, ?2)",
            params![title, cover],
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
        let cover = match edit.cover {
            Some(CoverEdit::Set(path)) => Some(Some(read_cover(&path)?)),
            Some(CoverEdit::Clear) => Some(None),
            None => None,
        };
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
             WHERE archived = ?1
             ORDER BY CASE WHEN ?2 THEN (
                 SELECT started_unix_ms FROM play_sessions
                 WHERE game_id = games.id AND ended_unix_ms IS NOT NULL
                 ORDER BY id DESC LIMIT 1
             ) END DESC, title COLLATE NOCASE, games.id",
        )?;
        let rows = query.query_map([archived, recent], Game::from_row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn set_archived(&self, id: i64, archived: bool) -> Result<()> {
        let updated = self.0.execute(
            "UPDATE games SET archived = ?2 WHERE id = ?1",
            params![id, archived],
        )?;
        if updated == 0 {
            bail!("No game entry for ID {id}");
        }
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

    pub fn enable_drive_sync(&self, id: i64) -> Result<DriveSync> {
        let game = self.game_details(id)?;
        if game.drive_sync != DriveSync::Disabled {
            return Ok(game.drive_sync);
        }
        self.0.execute(
            "INSERT INTO drive_save_links (game_id) VALUES (?1) ON CONFLICT DO NOTHING",
            [id],
        )?;
        Ok(self.game_details(id)?.drive_sync)
    }

    pub(crate) fn pending_drive_folder(&self, id: i64, account: &str) -> Result<Option<String>> {
        Ok(self
            .0
            .query_row(
                "SELECT pending_folder_id FROM drive_save_links
             WHERE game_id = ?1 AND pending_account_id = ?2",
                params![id, account],
                |row| row.get(0),
            )
            .optional()?)
    }

    pub(crate) fn reserve_drive_folder(&self, id: i64, account: &str, folder: &str) -> Result<()> {
        self.0.execute(
            "UPDATE drive_save_links SET pending_account_id = ?2, pending_folder_id = ?3
             WHERE game_id = ?1",
            params![id, account, folder],
        )?;
        Ok(())
    }

    pub(crate) fn bind_drive_folder(&self, id: i64, folder: String) -> Result<DriveSync> {
        self.0.execute(
            "UPDATE drive_save_links SET folder_id = ?2,
                                        pending_account_id = NULL, pending_folder_id = NULL
             WHERE game_id = ?1 AND folder_id IS NULL",
            params![id, folder],
        )?;
        Ok(self.game_details(id)?.drive_sync)
    }

    pub(crate) fn reserved_drive_root(&self, account: &str) -> Result<Option<String>> {
        Ok(self
            .0
            .query_row(
                "SELECT folder_id FROM drive_roots WHERE account_id = ?1",
                [account],
                |row| row.get(0),
            )
            .optional()?)
    }

    pub(crate) fn reserve_drive_root(&self, account: &str, folder: &str) -> Result<()> {
        self.0.execute(
            "INSERT INTO drive_roots (account_id, folder_id) VALUES (?1, ?2)
             ON CONFLICT (account_id) DO UPDATE SET folder_id = excluded.folder_id",
            params![account, folder],
        )?;
        Ok(())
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
        let active: bool = transaction.query_row(
            "SELECT EXISTS(SELECT 1 FROM play_sessions WHERE game_id = ?1 AND ended_unix_ms IS NULL)",
            [id],
            |row| row.get(0),
        )?;
        if active {
            bail!("游戏正在运行");
        }
        let worker_token =
            transaction.query_row("SELECT lower(hex(randomblob(16)))", [], |row| row.get(0))?;
        Ok(PendingSession {
            transaction,
            game_id: id,
            installation: game.installation,
            worker_token,
        })
    }

    pub(crate) fn finish_session(
        &self,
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
        // Session IDs preserve recording order across wall-clock adjustments.
        self.0
            .query_row(
                "WITH recorded AS (
                     SELECT MIN(id) AS first_id, MAX(id) AS last_id,
                            COALESCE(SUM(duration_ms), 0) AS total_played_ms
                     FROM play_sessions
                     WHERE game_id = ?1 AND ended_unix_ms IS NOT NULL
                 )
                 SELECT first_session.started_unix_ms, last_session.started_unix_ms,
                        recorded.total_played_ms
                 FROM games
                 CROSS JOIN recorded
                 LEFT JOIN play_sessions AS first_session ON first_session.id = recorded.first_id
                 LEFT JOIN play_sessions AS last_session ON last_session.id = recorded.last_id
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
             FROM play_sessions WHERE game_id = ?1 ORDER BY id DESC",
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

fn game_details(connection: &Connection, id: i64) -> Result<GameDetails> {
    connection
        .query_row(
            "SELECT title, cover IS NOT NULL, executable, args, working_directory, save_directory,
                    drive_save_links.game_id IS NOT NULL, folder_id
             FROM games JOIN installations ON games.id = installations.game_id
             LEFT JOIN drive_save_links ON games.id = drive_save_links.game_id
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
                let drive_sync = match row.get(7)? {
                    Some(folder_id) => DriveSync::Linked { folder_id },
                    None if row.get(6)? => DriveSync::Pending,
                    None => DriveSync::Disabled,
                };
                Ok(GameDetails {
                    title: row.get(0)?,
                    has_cover: row.get(1)?,
                    drive_sync,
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
    pub(crate) installation: Installation,
    pub(crate) worker_token: String,
}

impl PendingSession<'_> {
    pub(crate) fn confirm(
        self,
        started_unix_ms: u64,
        game_pid: u32,
        worker_pid: u32,
        game_created_at: u64,
    ) -> Result<i64> {
        self.transaction.execute(
            "INSERT INTO play_sessions
                 (game_id, started_unix_ms, game_pid, worker_pid, worker_token, game_created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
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
        Ok(session_id)
    }
}
