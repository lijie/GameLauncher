use super::{Library, game_title, validate_cover};
use anyhow::{Context, Result, ensure};
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{BufReader, BufWriter, Write};
use std::path::{Path, PathBuf};

const EXCHANGE_DIRECTORY: &str = "game-launcher-library-v1";

#[derive(Serialize)]
pub struct LibrarySync {
    pub published: usize,
    pub imported: usize,
    pub updated: usize,
}

#[derive(Eq, Ord, PartialEq, PartialOrd)]
pub(super) struct Revision {
    pub(super) number: i64,
    pub(super) change_id: String,
}

impl Revision {
    pub(super) fn parse(filename: &str) -> Option<(&str, Self)> {
        let mut parts = filename.strip_suffix(".json")?.split('.');
        let entry_id = parts.next()?;
        let number_text = parts.next()?;
        let number: i64 = number_text.parse().ok()?;
        let change_id = parts.next()?;
        (valid_id(entry_id)
            && (1..i64::MAX).contains(&number)
            && number_text == number.to_string()
            && valid_id(change_id)
            && parts.next().is_none())
        .then(|| {
            (
                entry_id,
                Self {
                    number,
                    change_id: change_id.to_owned(),
                },
            )
        })
    }

    pub(super) fn filename(&self, entry_id: &str) -> String {
        format!("{entry_id}.{}.{}.json", self.number, self.change_id)
    }
}

pub(super) fn valid_id(id: &str) -> bool {
    id.len() == 32
        && id
            .bytes()
            .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
}

#[derive(Deserialize, Serialize)]
struct Entry {
    title: String,
    cover: Option<Vec<u8>>,
    archived: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    added_unix_ms: Option<u64>,
}

pub(super) fn migrate(connection: &mut Connection) -> Result<()> {
    let migrated: bool = connection.query_row(
        "SELECT EXISTS(SELECT 1 FROM sqlite_schema WHERE name = 'entry_revisions')",
        [],
        |row| row.get(0),
    )?;
    if migrated {
        return Ok(());
    }
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    transaction.execute_batch(
        "CREATE TABLE IF NOT EXISTS entry_revisions (
             game_id INTEGER PRIMARY KEY REFERENCES games(id),
             entry_id TEXT NOT NULL UNIQUE,
             revision INTEGER NOT NULL CHECK (typeof(revision) = 'integer' AND revision > 0),
             change_id TEXT NOT NULL
         );
         INSERT INTO entry_revisions
         SELECT id, lower(hex(randomblob(16))), 1, lower(hex(randomblob(16)))
         FROM games WHERE id NOT IN (SELECT game_id FROM entry_revisions);
         CREATE TRIGGER IF NOT EXISTS track_new_entry AFTER INSERT ON games
         BEGIN
             INSERT INTO entry_revisions VALUES
                 (new.id, lower(hex(randomblob(16))), 1, lower(hex(randomblob(16))));
         END;
         CREATE TRIGGER IF NOT EXISTS track_entry_edit AFTER UPDATE OF title, cover, archived ON games
         WHEN new.title IS NOT old.title OR new.cover IS NOT old.cover OR new.archived IS NOT old.archived
         BEGIN
             UPDATE entry_revisions
             SET revision = revision + 1, change_id = lower(hex(randomblob(16)))
             WHERE game_id = new.id;
         END;",
    )?;
    transaction.commit()?;
    Ok(())
}

impl Library {
    pub fn sync_entries(&mut self, folder: &Path) -> Result<LibrarySync> {
        ensure!(folder.is_dir(), "请选择现有的游戏库同步文件夹");
        let exchange = folder.join(EXCHANGE_DIRECTORY);
        fs::create_dir_all(&exchange)?;
        let latest = latest_revisions(&exchange)?;
        let local = {
            let mut query = self.0.prepare(
                "SELECT game_id, entry_id, revision, change_id FROM entry_revisions
                          WHERE game_id NOT IN (SELECT source_id FROM entry_links)",
            )?;
            query
                .query_map([], |row| {
                    Ok((
                        row.get::<_, String>(1)?,
                        (
                            row.get::<_, i64>(0)?,
                            Revision {
                                number: row.get(2)?,
                                change_id: row.get(3)?,
                            },
                        ),
                    ))
                })?
                .collect::<rusqlite::Result<BTreeMap<_, _>>>()?
        };
        let mut summary = LibrarySync {
            published: 0,
            imported: 0,
            updated: 0,
        };
        let mut errors = Vec::new();

        for (entry_id, (game_id, revision)) in &local {
            let path = exchange.join(revision.filename(entry_id));
            match path.try_exists() {
                Ok(true) => continue,
                Ok(false) => {}
                Err(error) => {
                    errors.push(format!("{} · {error}", path.display()));
                    continue;
                }
            }
            // The payload and its revision must come from the same database state.
            let entry = self
                .0
                .query_row(
                    "SELECT title, cover, archived, added_unix_ms FROM games
                 JOIN entry_revisions ON game_id = games.id
                 WHERE games.id = ?1 AND revision = ?2 AND change_id = ?3",
                    params![game_id, revision.number, revision.change_id],
                    |row| {
                        Ok(Entry {
                            title: row.get(0)?,
                            cover: row.get(1)?,
                            archived: row.get(2)?,
                            added_unix_ms: row.get(3)?,
                        })
                    },
                )
                .optional()?;
            if let Some(entry) = entry {
                match publish(&path, &entry) {
                    Ok(written) => summary.published += usize::from(written),
                    Err(error) => errors.push(format!("{} · {error:#}", path.display())),
                }
            }
        }

        for (entry_id, (revision, path)) in latest {
            let existing = local.get(&entry_id);
            if existing.is_some_and(|(_, current)| *current >= revision) {
                continue;
            }
            match read_entry(&path) {
                Ok(entry) => self.apply_revision(&entry_id, &revision, entry, &mut summary)?,
                Err(error) => errors.push(format!("{error:#}")),
            }
        }
        ensure!(
            errors.is_empty(),
            "部分游戏条目未能同步：{}",
            errors.join("；")
        );
        Ok(summary)
    }

    fn apply_revision(
        &mut self,
        entry_id: &str,
        revision: &Revision,
        entry: Entry,
        summary: &mut LibrarySync,
    ) -> Result<()> {
        let Entry {
            title,
            cover,
            archived,
            added_unix_ms,
        } = entry;
        // Only lock SQLite after the Drive file has been read and validated.
        let transaction = self
            .0
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let current = transaction
            .query_row(
                "SELECT game_id, revision, change_id FROM entry_revisions WHERE entry_id = ?1",
                [entry_id],
                |row| {
                    Ok((
                        row.get::<_, i64>(0)?,
                        Revision {
                            number: row.get(1)?,
                            change_id: row.get(2)?,
                        },
                    ))
                },
            )
            .optional()?;
        let game_id = if let Some((game_id, current)) = &current {
            if current >= revision {
                return Ok(());
            }
            transaction.execute(
                "UPDATE games SET title = ?2, cover = ?3, archived = ?4,
                                  added_unix_ms = COALESCE(added_unix_ms, ?5) WHERE id = ?1",
                params![game_id, title, cover, archived, added_unix_ms],
            )?;
            *game_id
        } else {
            transaction.execute(
                "INSERT INTO games (title, cover, archived, added_unix_ms) VALUES (?1, ?2, ?3, ?4)",
                params![title, cover, archived, added_unix_ms],
            )?;
            let game_id = transaction.last_insert_rowid();
            transaction.execute(
                "INSERT INTO entries_with_possible_shared_saves VALUES (?1)",
                [game_id],
            )?;
            game_id
        };
        // The game write fires a trigger for local edits. Install the incoming identity
        // and revision explicitly so receiving an entry never creates another edit.
        transaction.execute(
            "UPDATE entry_revisions SET entry_id = ?2, revision = ?3, change_id = ?4
             WHERE game_id = ?1",
            params![game_id, entry_id, revision.number, revision.change_id],
        )?;
        transaction.commit()?;
        if current.is_some() {
            summary.updated += 1;
        } else {
            summary.imported += 1;
        }
        Ok(())
    }
}

pub(super) fn latest_revisions(exchange: &Path) -> Result<BTreeMap<String, (Revision, PathBuf)>> {
    let mut latest = BTreeMap::<String, (Revision, PathBuf)>::new();
    for file in fs::read_dir(exchange)? {
        let file = file?;
        if !file.file_type()?.is_file() {
            continue;
        }
        let name = file.file_name();
        if let Some((id, revision)) = name.to_str().and_then(Revision::parse)
            && latest
                .get(id)
                .is_none_or(|(current, _)| revision > *current)
        {
            latest.insert(id.to_owned(), (revision, file.path()));
        }
    }
    Ok(latest)
}

fn read_entry(path: &Path) -> Result<Entry> {
    let read = || -> Result<Entry> {
        let entry: Entry = serde_json::from_reader(BufReader::new(File::open(path)?))?;
        ensure!(game_title(&entry.title)? == entry.title, "无效的游戏名称");
        ensure!(
            entry
                .added_unix_ms
                .is_none_or(|time| time <= 8_640_000_000_000_000),
            "无效的添加时间"
        );
        if let Some(cover) = &entry.cover {
            validate_cover(cover)?;
        }
        Ok(entry)
    };
    read().with_context(|| format!("无法读取游戏条目版本 {}", path.display()))
}

fn publish(path: &Path, entry: &Entry) -> Result<bool> {
    let mut staging = tempfile::Builder::new()
        .prefix(".entry-")
        .suffix(".tmp")
        .tempfile_in(path.parent().context("游戏条目版本缺少父目录")?)?;
    let mut writer = BufWriter::new(staging.as_file_mut());
    serde_json::to_writer(&mut writer, entry)?;
    writer.flush()?;
    drop(writer);
    staging.as_file().sync_all()?;
    match staging.persist_noclobber(path) {
        Ok(_) => Ok(true),
        Err(error) if error.error.kind() == std::io::ErrorKind::AlreadyExists => Ok(false),
        Err(error) => {
            Err(error).with_context(|| format!("无法发布游戏条目版本 {}", path.display()))
        }
    }
}
