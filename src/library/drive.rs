use super::{Library, LibrarySync, directory_path, ensure_game_idle};
use anyhow::{Context, Result, ensure};
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Serialize)]
pub struct DriveSettings {
    pub root: Option<PathBuf>,
    pub confirmed: bool,
    pub candidate: Option<PathBuf>,
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InstallationChoice {
    Source,
    Target,
}

#[derive(Default)]
pub(crate) struct SaveState {
    pub base: Option<String>,
    pub fingerprint: Option<String>,
    pub local_error: Option<String>,
    pub drive_error: Option<String>,
}

pub(super) fn migrate(connection: &Connection) -> Result<()> {
    connection.execute_batch(
        "CREATE TABLE drive_settings (
             id INTEGER PRIMARY KEY CHECK (id = 1),
             root TEXT
         );
         CREATE TABLE entries_with_possible_shared_saves (
             game_id INTEGER PRIMARY KEY REFERENCES games(id)
         );
         INSERT INTO entries_with_possible_shared_saves SELECT id FROM games;
         CREATE TABLE entry_links (
             source_id INTEGER PRIMARY KEY REFERENCES games(id),
             target_id INTEGER NOT NULL REFERENCES games(id)
         );
         CREATE TABLE save_state (
             game_id INTEGER PRIMARY KEY REFERENCES games(id),
             base TEXT,
             fingerprint TEXT,
             local_error TEXT,
             drive_error TEXT
         );
         CREATE TABLE save_migrations (
             source TEXT NOT NULL,
             destination TEXT NOT NULL,
             PRIMARY KEY (source, destination)
         );
         PRAGMA user_version = 6;",
    )?;
    Ok(())
}

impl Library {
    fn configured_root(&self) -> Result<Option<Option<PathBuf>>> {
        Ok(self
            .0
            .query_row("SELECT root FROM drive_settings WHERE id = 1", [], |row| {
                Ok(row.get::<_, Option<String>>(0)?.map(PathBuf::from))
            })
            .optional()?)
    }

    pub fn drive_settings(&self) -> Result<DriveSettings> {
        let root = self.configured_root()?;
        Ok(DriveSettings {
            confirmed: root.is_some(),
            candidate: if root.as_ref().is_none_or(Option::is_none) {
                drive_candidate()
            } else {
                None
            },
            root: root.flatten(),
        })
    }

    pub fn configure_drive(&self, root: Option<PathBuf>) -> Result<()> {
        let root = root
            .map(|root| directory_path(root, "My Drive"))
            .transpose()?;
        if let Some(root) = &root {
            ensure!(
                Path::new(root).is_dir(),
                "请选择可访问的「我的云端硬盘」目录"
            );
            crate::drive::shared_folder(Path::new(root))?;
        }
        self.0.execute(
            "INSERT INTO drive_settings VALUES (1, ?1)
             ON CONFLICT (id) DO UPDATE SET root = excluded.root",
            [root],
        )?;
        Ok(())
    }

    pub(crate) fn drive_root(&self) -> Result<Option<PathBuf>> {
        Ok(self.configured_root()?.flatten())
    }

    pub(crate) fn drive_confirmed(&self) -> Result<bool> {
        Ok(self.configured_root()?.is_some())
    }

    pub fn sync_configured_entries(&mut self) -> Result<Option<LibrarySync>> {
        let Some(root) = self.drive_root()? else {
            return Ok(None);
        };
        self.sync_entries(&crate::drive::shared_folder(&root)?)
            .map(Some)
    }

    pub fn shared_entry_id(&self, game: i64) -> Result<String> {
        self.0
            .query_row(
                "SELECT entry_id FROM entry_revisions WHERE game_id = ?1",
                [game],
                |row| row.get(0),
            )
            .with_context(|| format!("找不到游戏条目 {game}"))
    }

    pub(crate) fn may_have_shared_saves(&self, game: i64) -> Result<bool> {
        Ok(self.0.query_row(
            "SELECT EXISTS(SELECT 1 FROM entries_with_possible_shared_saves WHERE game_id = ?1)",
            [game],
            |row| row.get(0),
        )?)
    }

    pub(crate) fn associated_ids(&self, game: i64) -> Result<Vec<i64>> {
        let mut query = self
            .0
            .prepare("SELECT source_id FROM entry_links WHERE target_id = ?1 ORDER BY source_id")?;
        let rows = query.query_map([game], |row| row.get(0))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub(crate) fn canonical_game(&self, game: i64) -> Result<i64> {
        Ok(self
            .0
            .query_row(
                "SELECT target_id FROM entry_links WHERE source_id = ?1",
                [game],
                |row| row.get(0),
            )
            .optional()?
            .unwrap_or(game))
    }

    pub(crate) fn legacy_save_folder(&self, game: i64) -> Result<Option<PathBuf>> {
        Ok(self
            .0
            .query_row(
                "SELECT directory FROM save_sync WHERE game_id = ?1",
                [game],
                |row| row.get::<_, String>(0),
            )
            .optional()?
            .map(PathBuf::from))
    }

    pub(crate) fn legacy_folder_id(&self, game: i64) -> Result<Option<String>> {
        let has_old_links: bool = self.0.query_row(
            "SELECT EXISTS(SELECT 1 FROM sqlite_schema WHERE name = 'drive_save_links')",
            [],
            |row| row.get(0),
        )?;
        if !has_old_links {
            return Ok(None);
        }
        Ok(self.0.query_row(
            "SELECT coalesce(folder_id, pending_folder_id) FROM drive_save_links WHERE game_id = ?1",
            [game], |row| row.get::<_, Option<String>>(0),
        ).optional()?.flatten())
    }

    pub(crate) fn migrated_saves(&self, source: &Path, destination: &Path) -> Result<bool> {
        Ok(self.0.query_row(
            "SELECT EXISTS(SELECT 1 FROM save_migrations WHERE source = ?1 AND destination = ?2)",
            params![
                source.to_str().context("旧存档目录路径无效")?,
                destination.to_str().context("Drive 路径无效")?
            ],
            |row| row.get(0),
        )?)
    }

    pub(crate) fn record_save_migration(&self, source: &Path, destination: &Path) -> Result<()> {
        self.0.execute(
            "INSERT OR IGNORE INTO save_migrations VALUES (?1, ?2)",
            params![
                source.to_str().context("旧存档目录路径无效")?,
                destination.to_str().context("Drive 路径无效")?
            ],
        )?;
        Ok(())
    }

    pub(crate) fn save_state(&self, game: i64) -> Result<SaveState> {
        Ok(self.0.query_row(
            "SELECT base, fingerprint, local_error, drive_error FROM save_state WHERE game_id = ?1",
            [game], |row| Ok(SaveState {
                base: row.get(0)?, fingerprint: row.get(1)?, local_error: row.get(2)?, drive_error: row.get(3)?,
            }),
        ).optional()?.unwrap_or_default())
    }

    pub(crate) fn record_save_base(
        &self,
        game: i64,
        base: Option<&str>,
        fingerprint: Option<&str>,
    ) -> Result<()> {
        self.0.execute(
            "INSERT INTO save_state (game_id, base, fingerprint) VALUES (?1, ?2, ?3)
             ON CONFLICT (game_id) DO UPDATE SET base = excluded.base, fingerprint = excluded.fingerprint",
            params![game, base, fingerprint],
        )?;
        Ok(())
    }

    pub(crate) fn record_save_result(
        &self,
        game: i64,
        local_error: Option<&str>,
        drive_error: Option<&str>,
    ) -> Result<()> {
        self.0.execute(
            "INSERT INTO save_state (game_id, local_error, drive_error) VALUES (?1, ?2, ?3)
             ON CONFLICT (game_id) DO UPDATE SET local_error = excluded.local_error, drive_error = excluded.drive_error",
            params![game, local_error, drive_error],
        )?;
        Ok(())
    }

    pub(crate) fn associate_entries(
        &mut self,
        source: i64,
        target: i64,
        choice: Option<InstallationChoice>,
    ) -> Result<()> {
        ensure!(source != target, "请选择另一个游戏条目");
        let transaction = self
            .0
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        for game in [source, target] {
            ensure_game_idle(&transaction, game)?;
            let available: bool = transaction.query_row(
                "SELECT EXISTS(SELECT 1 FROM games WHERE id = ?1
                  AND id NOT IN (SELECT source_id FROM entry_links))",
                [game],
                |row| row.get(0),
            )?;
            ensure!(available, "游戏条目 {game} 不可用于关联");
        }
        let installed = |game| {
            transaction.query_row(
                "SELECT EXISTS(SELECT 1 FROM installations WHERE game_id = ?1)",
                [game],
                |row| row.get::<_, bool>(0),
            )
        };
        let use_source = match (installed(source)?, installed(target)?) {
            (true, true) => matches!(
                choice.context("请选择要保留哪份本机安装配置")?,
                InstallationChoice::Source
            ),
            (true, false) => true,
            _ => false,
        };
        if use_source {
            transaction.execute("DELETE FROM installations WHERE game_id = ?1", [target])?;
            transaction.execute(
                "UPDATE installations SET game_id = ?2 WHERE game_id = ?1",
                [source, target],
            )?;
            // Keep the lineage that belongs to the selected local progress.
            transaction.execute("DELETE FROM save_state WHERE game_id = ?1", [target])?;
            transaction.execute(
                "UPDATE save_state SET game_id = ?2 WHERE game_id = ?1",
                [source, target],
            )?;
            // The launch preference belongs to the kept local installation.
            transaction.execute("DELETE FROM local_cheat_preference WHERE game_id = ?1", [target])?;
            transaction.execute(
                "UPDATE local_cheat_preference SET game_id = ?2 WHERE game_id = ?1",
                [source, target],
            )?;
        } else {
            transaction.execute("DELETE FROM installations WHERE game_id = ?1", [source])?;
            transaction.execute("DELETE FROM local_cheat_preference WHERE game_id = ?1", [source])?;
        }
        transaction.execute(
            "UPDATE play_sessions SET game_id = ?2 WHERE game_id = ?1",
            [source, target],
        )?;
        transaction.execute(
            "UPDATE tool_runs SET game_id = ?2 WHERE game_id = ?1",
            [source, target],
        )?;
        transaction.execute(
            "UPDATE games SET liked = 1
             WHERE id = ?2 AND liked = 0
               AND EXISTS(SELECT 1 FROM games WHERE id = ?1 AND liked != 0)",
            [source, target],
        )?;
        transaction.execute(
            "UPDATE entry_links SET target_id = ?2 WHERE target_id = ?1",
            [source, target],
        )?;
        transaction.execute("INSERT INTO entry_links VALUES (?1, ?2)", [source, target])?;
        let source_entry_id: String = transaction.query_row(
            "SELECT entry_id FROM entry_revisions WHERE game_id = ?1",
            [source],
            |row| row.get(0),
        )?;
        let target_entry_id: String = transaction.query_row(
            "SELECT entry_id FROM entry_revisions WHERE game_id = ?1",
            [target],
            |row| row.get(0),
        )?;
        super::guide_sync::migrate_guides_on_associate(
            &transaction,
            &source_entry_id,
            &target_entry_id,
        )?;
        transaction.commit()?;
        Ok(())
    }
}

fn drive_candidate() -> Option<PathBuf> {
    let mut candidates = Vec::new();
    // GetLogicalDrives has no caller-owned inputs and returns a drive-letter bit mask.
    let drives = unsafe { windows_sys::Win32::Storage::FileSystem::GetLogicalDrives() };
    for (index, letter) in ('A'..='Z').enumerate() {
        if drives & (1 << index) != 0 {
            candidates.extend(
                ["My Drive", "我的云端硬盘"]
                    .map(|name| PathBuf::from(format!("{letter}:\\{name}"))),
            );
        }
    }
    if let Some(profile) = std::env::var_os("USERPROFILE") {
        let profile = PathBuf::from(profile);
        candidates.extend(
            ["My Drive", "我的云端硬盘"].map(|name| profile.join("Google Drive").join(name)),
        );
    }
    let mut existing = candidates.into_iter().filter(|path| path.is_dir());
    let candidate = existing.next()?;
    existing.next().is_none().then_some(candidate)
}
