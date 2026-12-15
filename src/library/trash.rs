//! The cheat trash.
//!
//! Deleting a resource moves it to the trash: it disappears from the library, and its deletion
//! marker and time travel to every device. After the retention period (30 days unless the
//! player changes it; the period is shared through Drive) or when the player confirms, it is
//! deleted permanently. The marker stays so offline devices cannot bring it back.
//!
//! Permanent deletion only reclaims what nothing else needs: versions that a tool run in
//! cheat history or a pending choice still names are kept (with the versions they were built
//! on), and an original stays while any remaining version, of this resource or another, lists
//! it. A resource with pending choices of its own waits until they are settled.
use super::Library;
use super::catalog::{Metadata, VersionData};
use anyhow::{Result, ensure};
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use serde::Serialize;
use std::collections::BTreeSet;

pub const DEFAULT_DAYS: u32 = 30;
pub const MAX_DAYS: u32 = 3650;
const DAY_MS: i64 = 24 * 60 * 60 * 1000;

/// Version 18: deletion times, permanent deletion and the shared retention period.
pub(super) fn migrate(db: &Connection) -> Result<()> {
    db.execute_batch(
        "ALTER TABLE cheat_resources ADD COLUMN deleted_unix_ms INTEGER;
         ALTER TABLE cheat_resources ADD COLUMN purged INTEGER NOT NULL DEFAULT 0;
         -- Resources deleted before the trash existed start their period now.
         UPDATE cheat_resources
         SET deleted_unix_ms = CAST((julianday('now') - 2440587.5) * 86400000 AS INTEGER)
         WHERE deleted = 1;
         CREATE TABLE cheat_trash_settings (
             id INTEGER PRIMARY KEY CHECK(id = 1),
             days INTEGER NOT NULL
         );
         -- Originals removed here that may also be removed from Drive at the next sync.
         CREATE TABLE cheat_sync_freed (object_id TEXT PRIMARY KEY NOT NULL);
         PRAGMA user_version = 18;",
    )?;
    Ok(())
}

/// A resource in the trash.
#[derive(Debug, Clone, Serialize)]
pub struct TrashedCheat {
    pub id: String,
    pub entry_id: Option<String>,
    pub metadata: Metadata,
    pub deleted_unix_ms: i64,
    /// When it will be deleted permanently under the current retention period.
    pub expires_unix_ms: i64,
}

pub(crate) fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64)
}

pub(super) fn valid_days(days: u32) -> Result<()> {
    ensure!((1..=MAX_DAYS).contains(&days), "保留期须为 1 到 {MAX_DAYS} 天");
    Ok(())
}

/// Pending choices that belong to the resource itself or the notes of its versions.
fn has_own_conflicts(db: &Connection, resource: &str) -> Result<bool> {
    Ok(db
        .prepare(
            "SELECT 1 FROM cheat_conflicts WHERE record = 'resource/' || ?1
             OR record IN (SELECT 'note/' || id FROM cheat_versions WHERE resource_id = ?1)",
        )?
        .exists([resource])?)
}

/// Remove what a permanently deleted resource no longer needs. Safe to run again: versions
/// kept for history or a pending choice go once nothing names them any more.
pub(super) fn reclaim(db: &Connection, resource: &str) -> Result<()> {
    let versions: Vec<(String, Option<String>, String)> = db
        .prepare("SELECT id, parent_id, data FROM cheat_versions WHERE resource_id = ?1")?
        .query_map([resource], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
        .collect::<rusqlite::Result<_>>()?;
    let mut referenced = db.prepare(
        "SELECT 1 WHERE EXISTS (SELECT 1 FROM tool_runs WHERE version_id = ?1)
         OR EXISTS (SELECT 1 FROM cheat_conflicts WHERE instr(candidates, ?1) > 0)",
    )?;
    let mut kept = BTreeSet::new();
    for (id, _, _) in &versions {
        if referenced.exists([id])? {
            kept.insert(id.clone());
        }
    }
    // A kept version needs the versions it was built on.
    loop {
        let parents: Vec<String> = versions
            .iter()
            .filter(|(id, _, _)| kept.contains(id))
            .filter_map(|(_, parent, _)| parent.clone())
            .filter(|parent| !kept.contains(parent))
            .collect();
        if parents.is_empty() {
            break;
        }
        kept.extend(parents);
    }
    let mut removed: Vec<&(String, Option<String>, String)> =
        versions.iter().filter(|(id, _, _)| !kept.contains(id)).collect();
    let mut freed = BTreeSet::new();
    for (id, _, data) in &removed {
        let data: VersionData = serde_json::from_str(data)?;
        freed.extend(data.files.into_iter().map(|f| f.object_id));
        db.execute("DELETE FROM cheat_defaults WHERE version_id = ?1", [id])?;
        db.execute("DELETE FROM cheat_notes WHERE version_id = ?1", [id])?;
        db.execute("DELETE FROM cheat_conflicts WHERE record = 'note/' || ?1", [id])?;
        db.execute("DELETE FROM cheat_sync_published WHERE item = 'version/' || ?1", [id])?;
        db.execute("DELETE FROM cheat_sync_records WHERE key = 'note/' || ?1", [id])?;
    }
    // Children before the versions they were built on.
    while !removed.is_empty() {
        let before = removed.len();
        let parents: BTreeSet<&String> = removed.iter().filter_map(|(_, p, _)| p.as_ref()).collect();
        removed.retain(|(id, _, _)| {
            if parents.contains(id) {
                return true;
            }
            db.execute("DELETE FROM cheat_versions WHERE id = ?1", [id]).is_err()
        });
        ensure!(removed.len() < before, "无法删除资源版本");
    }
    let mut in_use = db.prepare(
        "SELECT 1 FROM cheat_versions v, json_each(v.data, '$.files') f
         WHERE json_extract(f.value, '$.object_id') = ?1",
    )?;
    for object in freed {
        if in_use.exists([&object])? {
            continue;
        }
        db.execute("DELETE FROM cheat_objects WHERE id = ?1", [&object])?;
        db.execute("DELETE FROM cheat_sync_damaged WHERE object_id = ?1", [&object])?;
        db.execute("DELETE FROM cheat_sync_published WHERE item = 'object/' || ?1", [&object])?;
        db.execute("INSERT OR IGNORE INTO cheat_sync_freed VALUES (?1)", [&object])?;
    }
    Ok(())
}

impl Library {
    /// Days a deleted resource stays in the trash. Shared by every device.
    pub fn cheat_trash_days(&self) -> Result<u32> {
        Ok(self
            .0
            .query_row("SELECT days FROM cheat_trash_settings WHERE id = 1", [], |r| r.get(0))
            .optional()?
            .unwrap_or(DEFAULT_DAYS))
    }

    pub fn set_cheat_trash_days(&mut self, days: u32) -> Result<()> {
        valid_days(days)?;
        self.0.execute(
            "INSERT INTO cheat_trash_settings VALUES (1, ?1)
             ON CONFLICT(id) DO UPDATE SET days = excluded.days",
            [days],
        )?;
        Ok(())
    }

    /// Resources in the trash, most recently deleted first.
    pub fn cheat_trash(&self) -> Result<Vec<TrashedCheat>> {
        let period = i64::from(self.cheat_trash_days()?) * DAY_MS;
        let mut query = self.0.prepare(
            "SELECT id, entry_id, metadata, deleted_unix_ms FROM cheat_resources
             WHERE deleted = 1 AND purged = 0 ORDER BY deleted_unix_ms DESC, id",
        )?;
        let rows = query.query_map([], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get::<_, String>(2)?, r.get::<_, Option<i64>>(3)?))
        })?;
        let mut trash = Vec::new();
        for row in rows {
            let (id, entry_id, metadata, deleted) = row?;
            let deleted = deleted.unwrap_or_else(now_ms);
            trash.push(TrashedCheat {
                id,
                entry_id,
                metadata: serde_json::from_str(&metadata)?,
                deleted_unix_ms: deleted,
                expires_unix_ms: deleted + period,
            });
        }
        Ok(trash)
    }

    /// Take a resource out of the trash with its versions, association and defaults.
    pub fn restore_cheat(&mut self, resource: &str) -> Result<()> {
        ensure!(
            self.0.execute(
                "UPDATE cheat_resources SET deleted = 0, deleted_unix_ms = NULL
                 WHERE id = ?1 AND deleted = 1 AND purged = 0",
                [resource],
            )? == 1,
            "回收站中没有这项资源"
        );
        Ok(())
    }

    /// Delete a resource in the trash permanently, on every device. Ask the player first.
    pub fn purge_cheat(&mut self, resource: &str) -> Result<()> {
        let tx = self.0.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let trashed = tx
            .prepare("SELECT 1 FROM cheat_resources WHERE id = ?1 AND deleted = 1 AND purged = 0")?
            .exists([resource])?;
        ensure!(trashed, "回收站中没有这项资源");
        ensure!(!has_own_conflicts(&tx, resource)?, "请先处理这项资源的待裁决项");
        tx.execute("UPDATE cheat_resources SET purged = 1 WHERE id = ?1", [resource])?;
        reclaim(&tx, resource)?;
        tx.commit()?;
        Ok(())
    }

    /// Delete permanently what has been in the trash for the whole retention period at `now`,
    /// and reclaim what earlier deletions had to keep and nothing names any more.
    /// Returns the resources deleted permanently by this call. A resource that cannot be
    /// reclaimed stays as it is and is tried again next time; it does not stop the others.
    pub fn purge_expired_cheats(&mut self, now_unix_ms: i64) -> Result<Vec<String>> {
        let period = i64::from(self.cheat_trash_days()?) * DAY_MS;
        let expired: Vec<String> = self
            .0
            .prepare(
                "SELECT id FROM cheat_resources WHERE deleted = 1 AND purged = 0
                 AND deleted_unix_ms IS NOT NULL AND deleted_unix_ms + ?1 <= ?2 ORDER BY rowid",
            )?
            .query_map(params![period, now_unix_ms], |r| r.get(0))?
            .collect::<rusqlite::Result<_>>()?;
        let mut purged = Vec::new();
        let mut failed = Vec::new();
        for id in expired {
            // Pending choices wait for the player; the resource is reclaimed after.
            if has_own_conflicts(&self.0, &id)? {
                continue;
            }
            match self.purge_cheat(&id) {
                Ok(()) => purged.push(id),
                Err(error) => failed.push(format!("资源 {id} · {error:#}")),
            }
        }
        let leftovers: Vec<String> = self
            .0
            .prepare(
                "SELECT DISTINCT r.id FROM cheat_resources r
                 JOIN cheat_versions v ON v.resource_id = r.id WHERE r.purged = 1",
            )?
            .query_map([], |r| r.get(0))?
            .collect::<rusqlite::Result<_>>()?;
        for id in leftovers {
            let tx = self.0.transaction_with_behavior(TransactionBehavior::Immediate)?;
            match reclaim(&tx, &id) {
                Ok(()) => tx.commit()?,
                Err(error) => failed.push(format!("资源 {id} · {error:#}")),
            }
        }
        ensure!(failed.is_empty(), "部分资源未能永久删除：{}", failed.join("；"));
        Ok(purged)
    }
}
