use anyhow::{Context, Result, bail};
use rusqlite::{
    Connection, ErrorCode, OptionalExtension, Transaction, TransactionBehavior, params,
};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::time::Duration;
use std::{env, fs};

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
}

#[derive(Deserialize)]
pub struct Installation {
    pub executable: PathBuf,
    pub args: Vec<String>,
    pub working_directory: Option<PathBuf>,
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
        let connection = Connection::open(directory.join("library.sqlite3"))?;
        connection.busy_timeout(Duration::from_secs(5))?;
        connection.execute_batch(
            "PRAGMA journal_mode = WAL;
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
             ON play_sessions(game_id) WHERE ended_unix_ms IS NULL;",
        )?;
        Ok(Self(connection))
    }

    pub fn add(
        &mut self,
        title: String,
        installation: Installation,
        cover_path: Option<&Path>,
    ) -> Result<Game> {
        let title = title.trim();
        if title.is_empty() {
            bail!("Game title cannot be empty");
        }
        let executable = std::path::absolute(installation.executable)?;
        if !executable
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("exe"))
        {
            bail!("Choose a game executable (.exe)");
        }
        if fs::metadata(&executable).is_ok_and(|metadata| !metadata.is_file()) {
            bail!("Game executable must be a file");
        }
        let working_directory = installation
            .working_directory
            .map(std::path::absolute)
            .transpose()?;
        let working_directory = working_directory
            .as_deref()
            .map(|directory| {
                if fs::metadata(directory).is_ok_and(|metadata| !metadata.is_dir()) {
                    bail!("Working directory must be a folder");
                }
                directory
                    .to_str()
                    .context("Working directory contains invalid Unicode")
            })
            .transpose()?;
        let cover = cover_path.map(fs::read).transpose()?;
        if cover
            .as_ref()
            .is_some_and(|bytes| !bytes.starts_with(&[0xff, 0xd8, 0xff]))
        {
            bail!("Choose a JPEG cover");
        }
        let transaction = self.0.transaction()?;
        transaction.execute(
            "INSERT INTO games (title, cover) VALUES (?1, ?2)",
            params![title, cover],
        )?;
        let id = transaction.last_insert_rowid();
        transaction.execute(
            "INSERT INTO installations (game_id, executable, args, working_directory)
             VALUES (?1, ?2, ?3, ?4)",
            params![
                id,
                executable
                    .to_str()
                    .context("Executable path contains invalid Unicode")?,
                serde_json::to_string(&installation.args)?,
                working_directory,
            ],
        )?;
        transaction.commit()?;
        Ok(Game {
            id,
            title: title.to_owned(),
            has_cover: cover.is_some(),
        })
    }

    pub fn games(&self) -> Result<Vec<Game>> {
        let mut query = self.0.prepare(
            "SELECT id, title, cover IS NOT NULL FROM games ORDER BY title COLLATE NOCASE, id",
        )?;
        let rows = query.query_map([], |row| {
            Ok(Game {
                id: row.get(0)?,
                title: row.get(1)?,
                has_cover: row.get(2)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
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
        let (executable, args, working_directory): (String, String, Option<String>) = transaction
            .query_row(
                "SELECT executable, args, working_directory FROM installations WHERE game_id = ?1",
                [id],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .optional()?
            .with_context(|| format!("No local installation for game {id}"))?;
        let active: bool = transaction.query_row(
            "SELECT EXISTS(SELECT 1 FROM play_sessions WHERE game_id = ?1 AND ended_unix_ms IS NULL)",
            [id],
            |row| row.get(0),
        )?;
        if active {
            bail!("游戏正在运行");
        }
        let installation = Installation {
            executable: PathBuf::from(executable),
            args: serde_json::from_str(&args)?,
            working_directory: working_directory.map(PathBuf::from),
        };
        Ok(PendingSession {
            transaction,
            game_id: id,
            installation,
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
             WHERE id = ?4",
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

    pub fn play_stats(&self, id: i64) -> Result<PlayStats> {
        // Session IDs preserve recording order across wall-clock adjustments.
        self.0
            .query_row(
                "WITH completed AS (
                     SELECT MIN(id) AS first_id, MAX(id) AS last_id,
                            COALESCE(SUM(duration_ms), 0) AS total_played_ms
                     FROM play_sessions
                     WHERE game_id = ?1 AND ended_unix_ms IS NOT NULL
                 )
                 SELECT first_session.started_unix_ms, last_session.started_unix_ms,
                        completed.total_played_ms
                 FROM games
                 CROSS JOIN completed
                 LEFT JOIN play_sessions AS first_session ON first_session.id = completed.first_id
                 LEFT JOIN play_sessions AS last_session ON last_session.id = completed.last_id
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
        let mut query = self.0.prepare(
            "SELECT id, game_pid, worker_pid, started_unix_ms, ended_unix_ms, duration_ms, exit_code
             FROM play_sessions WHERE game_id = ?1 ORDER BY id DESC",
        )?;
        let rows = query.query_map([id], |row| {
            Ok(PlaySession {
                id: row.get(0)?,
                game_pid: row.get(1)?,
                worker_pid: row.get(2)?,
                started_unix_ms: row.get(3)?,
                ended_unix_ms: row.get(4)?,
                duration_ms: row.get(5)?,
                exit_code: row.get(6)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }
}

pub(crate) struct PendingSession<'a> {
    transaction: Transaction<'a>,
    game_id: i64,
    pub(crate) installation: Installation,
}

impl PendingSession<'_> {
    pub(crate) fn confirm(
        self,
        started_unix_ms: u64,
        game_pid: u32,
        worker_pid: u32,
    ) -> Result<i64> {
        self.transaction.execute(
            "INSERT INTO play_sessions (game_id, started_unix_ms, game_pid, worker_pid)
             VALUES (?1, ?2, ?3, ?4)",
            params![self.game_id, started_unix_ms, game_pid, worker_pid],
        )?;
        let session_id = self.transaction.last_insert_rowid();
        self.transaction.commit()?;
        Ok(session_id)
    }
}
