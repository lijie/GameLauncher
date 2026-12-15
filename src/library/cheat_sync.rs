//! Exchange cheats through the desktop Drive folder (ADR 0004).
//!
//! `GameLauncher/Cheats` holds:
//! - `Objects/<sha256>`: immutable original bytes.
//! - `Resources/<id>/versions/<version>.json`: immutable version manifests
//!   (rewritten only when the Drive copy is partial or damaged).
//! - `Resources/<id>/<id>.<rev>.<change>.json`: resource metadata, association and timing.
//! - `Defaults/<entry>.<rev>.<change>.json`: the shared default version of a game entry.
//!
//! Trust, tool paths, the always-launch preference and local default overrides stay local.
//! The local database is committed first. A failed publish is retried by the next sync,
//! because the local state still differs from the last state recorded as exchanged.
use super::catalog::{Kind, Metadata, VersionData};
use super::packages::{digest, validate_synced_version};
use super::sync::{Revision, latest_revisions, valid_id};
use super::tools::Timing;
use super::Library;
use anyhow::{Context, Result, ensure};
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

const RECORD_LIMIT: u64 = 64 * 1024 * 1024;
const OBJECT_LIMIT: u64 = 256 * 1024 * 1024;

/// Version 14: what this device last exchanged, so later syncs only do the difference,
/// and a creation order for versions that every device shares.
pub(super) fn migrate(db: &Connection) -> Result<()> {
    db.execute_batch(
        "ALTER TABLE cheat_versions ADD COLUMN sequence INTEGER;
         UPDATE cheat_versions SET sequence = rowid;
         -- Unique on this device and after every version it has seen, so local order holds.
         CREATE TRIGGER sequence_cheat_version AFTER INSERT ON cheat_versions
         WHEN new.sequence IS NULL
         BEGIN
            UPDATE cheat_versions SET sequence = max(
                CAST((julianday('now') - 2440587.5) * 86400000 AS INTEGER),
                (SELECT coalesce(max(sequence), 0) + 1 FROM cheat_versions))
            WHERE rowid = new.rowid;
         END;
         CREATE TABLE cheat_sync_records (
             key TEXT PRIMARY KEY NOT NULL,
             revision INTEGER NOT NULL,
             change_id TEXT NOT NULL,
             hash TEXT NOT NULL
         );
         CREATE TABLE cheat_sync_published (item TEXT PRIMARY KEY NOT NULL);
         CREATE TABLE cheat_sync_damaged (object_id TEXT PRIMARY KEY NOT NULL);
         PRAGMA user_version = 14;",
    )?;
    Ok(())
}

#[derive(Debug, Default, Serialize)]
pub struct CheatSync {
    /// Files written to Drive.
    pub published: usize,
    /// Resources, versions, defaults and complete originals taken from Drive.
    pub received: usize,
    /// Items seen on Drive that wait for something else to arrive first.
    pub waiting: usize,
    pub warnings: Vec<String>,
}

/// Whether a version's originals are all here. Only `Complete` can be copied or opened.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Availability {
    Complete,
    /// The manifest arrived and some originals have not.
    Syncing,
    /// An original arrived but did not match its hash. It is fetched again next sync.
    Damaged,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct VersionRecord {
    schema_version: u32,
    resource_id: String,
    /// Creation order, so history lists the same way on every device.
    sequence: i64,
    kind: Kind,
    data: VersionData,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct RecordFile<T> {
    schema_version: u32,
    /// The change this one was made on, kept for merging concurrent edits.
    base: Option<String>,
    body: T,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct ResourceBody {
    metadata: Metadata,
    entry_id: Option<String>,
    timing: Option<Timing>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct DefaultBody {
    version_id: Option<String>,
}

#[derive(Clone, Copy)]
enum Record {
    Resource,
    Default,
}

struct Exchange {
    objects: PathBuf,
    resources: PathBuf,
    defaults: PathBuf,
}

struct RecordState {
    revision: Revision,
    hash: String,
}

fn create_dir(path: &Path) -> Result<()> {
    if !path.is_dir() {
        fs::create_dir_all(path).with_context(|| format!("无法创建目录 {}", path.display()))?;
    }
    Ok(())
}

fn read_limited(path: &Path, limit: u64) -> Result<Vec<u8>> {
    let length = fs::metadata(path)?.len();
    ensure!(length <= limit, "文件超限");
    Ok(fs::read(path)?)
}

fn read_json<T: DeserializeOwned>(path: &Path) -> Result<T> {
    serde_json::from_slice(&read_limited(path, RECORD_LIMIT)?)
        .with_context(|| format!("无法读取 {}", path.display()))
}

/// Write through a staging file in the same folder so readers never see a partial file.
fn write_atomic(path: &Path, bytes: &[u8]) -> Result<()> {
    let mut staging = tempfile::Builder::new()
        .prefix(".cheat-")
        .suffix(".tmp")
        .tempfile_in(path.parent().context("缺少父目录")?)?;
    staging.write_all(bytes)?;
    staging.as_file().sync_all()?;
    staging
        .persist(path)
        .with_context(|| format!("无法写入 {}", path.display()))?;
    Ok(())
}

/// The body of a record file in the form `local_body` produces, for comparison.
fn remote_body(kind: Record, path: &Path) -> Result<Vec<u8>> {
    Ok(match kind {
        Record::Resource => {
            serde_json::to_vec(&read_json::<RecordFile<ResourceBody>>(path)?.body)?
        }
        Record::Default => serde_json::to_vec(&read_json::<RecordFile<DefaultBody>>(path)?.body)?,
    })
}

fn random_id() -> Result<String> {
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes).map_err(|e| anyhow::anyhow!("{e}"))?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

fn valid_object(id: &str) -> bool {
    id.len() == 64 && id.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

impl Library {
    /// Exchange cheats with `folder`, the shared `GameLauncher` folder.
    /// Sync game entries first so incoming associations can find their entry.
    pub fn sync_cheats(&mut self, folder: &Path) -> Result<CheatSync> {
        ensure!(folder.is_dir(), "无法访问同步目录 {}", folder.display());
        let root = folder.join("Cheats");
        let exchange = Exchange {
            objects: root.join("Objects"),
            resources: root.join("Resources"),
            defaults: root.join("Defaults"),
        };
        for dir in [&exchange.objects, &exchange.resources, &exchange.defaults] {
            create_dir(dir)?;
        }
        let mut report = CheatSync::default();
        // Content before manifests before records, so a reader rarely waits.
        self.publish_objects(&exchange, &mut report)?;
        self.publish_versions(&exchange, &mut report)?;

        let mut resources: BTreeSet<String> = self
            .cheat_resources()?
            .into_iter()
            .map(|r| r.id)
            .collect();
        for dir in fs::read_dir(&exchange.resources)? {
            let dir = dir?;
            if let Some(id) = dir.file_name().to_str()
                && valid_id(id)
                && dir.file_type()?.is_dir()
            {
                resources.insert(id.to_owned());
            }
        }
        for id in &resources {
            let dir = exchange.resources.join(id);
            if let Err(error) = self.sync_record(Record::Resource, id, &dir, &mut report) {
                report.warnings.push(format!("资源 {id} · {error:#}"));
            }
        }
        self.receive_versions(&exchange, &mut report)?;
        self.receive_objects(&exchange, &mut report)?;

        let mut defaults: BTreeSet<String> = {
            let mut query = self.0.prepare(
                "SELECT entry_id FROM cheat_defaults WHERE local = 0
                 UNION SELECT substr(key, length('default/') + 1) FROM cheat_sync_records
                 WHERE key LIKE 'default/%'",
            )?;
            query
                .query_map([], |r| r.get(0))?
                .collect::<rusqlite::Result<_>>()?
        };
        defaults.extend(latest_revisions(&exchange.defaults)?.into_keys());
        for entry in &defaults {
            if let Err(error) =
                self.sync_record(Record::Default, entry, &exchange.defaults, &mut report)
            {
                report.warnings.push(format!("默认版本 {entry} · {error:#}"));
            }
        }
        Ok(report)
    }

    pub fn cheat_availability(&self, version: &str) -> Result<Availability> {
        let raw: String = self
            .0
            .query_row(
                "SELECT data FROM cheat_versions WHERE id = ?1",
                [version],
                |r| r.get(0),
            )
            .context("找不到版本")?;
        let data: VersionData = serde_json::from_str(&raw)?;
        let mut state = Availability::Complete;
        for file in &data.files {
            if self.has_object(&file.object_id)? {
                continue;
            }
            let damaged = self
                .0
                .prepare("SELECT 1 FROM cheat_sync_damaged WHERE object_id = ?1")?
                .exists([&file.object_id])?;
            if damaged {
                return Ok(Availability::Damaged);
            }
            state = Availability::Syncing;
        }
        Ok(state)
    }

    fn has_object(&self, id: &str) -> Result<bool> {
        Ok(self
            .0
            .prepare("SELECT 1 FROM cheat_objects WHERE id = ?1")?
            .exists([id])?)
    }

    fn mark_published(&self, item: &str) -> Result<()> {
        self.0
            .execute("INSERT OR IGNORE INTO cheat_sync_published VALUES (?1)", [item])?;
        Ok(())
    }

    fn published_items(&self) -> Result<BTreeSet<String>> {
        Ok(self
            .0
            .prepare("SELECT item FROM cheat_sync_published")?
            .query_map([], |r| r.get(0))?
            .collect::<rusqlite::Result<_>>()?)
    }

    /// Hash a Drive copy once; afterwards a size check per sync finds copies that were
    /// truncated or removed after publishing, and they are written again.
    fn publish_objects(&self, exchange: &Exchange, report: &mut CheatSync) -> Result<()> {
        let published = self.published_items()?;
        let objects: Vec<(String, u64)> = self
            .0
            .prepare("SELECT id, length(bytes) FROM cheat_objects")?
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?;
        for (id, length) in objects {
            let path = exchange.objects.join(&id);
            let size = fs::metadata(&path).ok().filter(|m| m.is_file()).map(|m| m.len());
            let item = format!("object/{id}");
            if published.contains(&item) && size == Some(length) {
                continue;
            }
            let result = (|| -> Result<()> {
                let intact = size == Some(length)
                    && read_limited(&path, OBJECT_LIMIT).is_ok_and(|b| digest(&b) == id);
                if !intact {
                    let bytes: Vec<u8> = self.0.query_row(
                        "SELECT bytes FROM cheat_objects WHERE id = ?1",
                        [&id],
                        |r| r.get(0),
                    )?;
                    ensure!(digest(&bytes) == id, "本机原件损坏");
                    write_atomic(&path, &bytes)?;
                    report.published += 1;
                }
                self.mark_published(&item)
            })();
            if let Err(error) = result {
                report.warnings.push(format!("原件 {id} · {error:#}"));
            }
        }
        Ok(())
    }

    fn publish_versions(&self, exchange: &Exchange, report: &mut CheatSync) -> Result<()> {
        let published = self.published_items()?;
        let versions: Vec<(String, String, String, String, i64)> = self
            .0
            .prepare(
                "SELECT v.id, v.resource_id, v.data, r.metadata, v.sequence FROM cheat_versions v
                 JOIN cheat_resources r ON r.id = v.resource_id ORDER BY v.sequence, v.id",
            )?
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)))?
            .collect::<rusqlite::Result<_>>()?;
        for (id, resource, data, metadata, sequence) in versions {
            let item = format!("version/{id}");
            let result = (|| -> Result<()> {
                let data: VersionData = serde_json::from_str(&data)?;
                let metadata: Metadata = serde_json::from_str(&metadata)?;
                let kind = data
                    .imported_metadata
                    .as_ref()
                    .map_or(metadata.kind, |m| m.kind);
                let bytes = serde_json::to_vec(&VersionRecord {
                    schema_version: 1,
                    resource_id: resource.clone(),
                    sequence,
                    kind,
                    data,
                })?;
                let dir = exchange.resources.join(&resource).join("versions");
                create_dir(&dir)?;
                let path = dir.join(format!("{id}.json"));
                // Manifests never change; a differing copy is partial or damaged.
                let size = fs::metadata(&path).ok().filter(|m| m.is_file()).map(|m| m.len());
                let intact = size == Some(bytes.len() as u64)
                    && (published.contains(&item)
                        || fs::read(&path).ok().as_deref() == Some(&bytes[..]));
                if !intact {
                    write_atomic(&path, &bytes)?;
                    report.published += 1;
                }
                self.mark_published(&item)
            })();
            if let Err(error) = result {
                report.warnings.push(format!("版本 {id} · {error:#}"));
            }
        }
        Ok(())
    }

    fn record_state(&self, key: &str) -> Result<Option<RecordState>> {
        Ok(self
            .0
            .query_row(
                "SELECT revision, change_id, hash FROM cheat_sync_records WHERE key = ?1",
                [key],
                |r| {
                    Ok(RecordState {
                        revision: Revision {
                            number: r.get(0)?,
                            change_id: r.get(1)?,
                        },
                        hash: r.get(2)?,
                    })
                },
            )
            .optional()?)
    }

    fn save_record_state(&self, key: &str, revision: &Revision, hash: &str) -> Result<()> {
        self.0.execute(
            "INSERT INTO cheat_sync_records VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(key) DO UPDATE SET revision = excluded.revision,
                 change_id = excluded.change_id, hash = excluded.hash",
            params![key, revision.number, revision.change_id, hash],
        )?;
        Ok(())
    }

    /// The exchanged form of the local state, or None when there is nothing to share.
    fn local_body(&self, kind: Record, id: &str, known: bool) -> Result<Option<Vec<u8>>> {
        match kind {
            Record::Resource => {
                let row: Option<(Option<String>, String)> = self
                    .0
                    .query_row(
                        "SELECT entry_id, metadata FROM cheat_resources WHERE id = ?1",
                        [id],
                        |r| Ok((r.get(0)?, r.get(1)?)),
                    )
                    .optional()?;
                let Some((entry_id, metadata)) = row else {
                    return Ok(None);
                };
                let timing: Option<String> = self
                    .0
                    .query_row(
                        "SELECT timing FROM cheat_timing WHERE resource_id = ?1",
                        [id],
                        |r| r.get(0),
                    )
                    .optional()?;
                Ok(Some(serde_json::to_vec(&ResourceBody {
                    metadata: serde_json::from_str(&metadata)?,
                    entry_id,
                    timing: timing.map(|t| serde_json::from_str(&t)).transpose()?,
                })?))
            }
            Record::Default => {
                let version_id: Option<String> = self
                    .0
                    .query_row(
                        "SELECT version_id FROM cheat_defaults WHERE entry_id = ?1 AND local = 0",
                        [id],
                        |r| r.get(0),
                    )
                    .optional()?;
                // An unset default is only news once this device has exchanged one.
                if version_id.is_none() && !known {
                    return Ok(None);
                }
                Ok(Some(serde_json::to_vec(&DefaultBody { version_id })?))
            }
        }
    }

    /// Apply a remote body. Returns false when it must wait for something to arrive.
    fn apply_body(&mut self, kind: Record, id: &str, path: &Path) -> Result<bool> {
        let tx = self
            .0
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let entry_known = |entry: &str| -> rusqlite::Result<bool> {
            tx.prepare("SELECT 1 FROM entry_revisions WHERE entry_id = ?1")?
                .exists([entry])
        };
        match kind {
            Record::Resource => {
                let file: RecordFile<ResourceBody> = read_json(path)?;
                ensure!(file.schema_version == 1, "不支持的同步格式");
                let mut body = file.body;
                ensure!(!body.metadata.name.trim().is_empty(), "资源缺少名称");
                if let Some(entry) = &body.entry_id {
                    if !entry_known(entry)? {
                        return Ok(false);
                    }
                    // An entry this device merged into another: follow it to the kept entry.
                    let kept: Option<String> = tx
                        .query_row(
                            "SELECT kept.entry_id FROM entry_revisions merged
                             JOIN entry_links ON source_id = merged.game_id
                             JOIN entry_revisions kept ON kept.game_id = target_id
                             WHERE merged.entry_id = ?1",
                            [entry],
                            |r| r.get(0),
                        )
                        .optional()?;
                    if kept.is_some() {
                        body.entry_id = kept;
                    }
                }
                tx.execute(
                    "INSERT INTO cheat_resources(id, entry_id, metadata) VALUES (?1, ?2, ?3)
                     ON CONFLICT(id) DO UPDATE SET entry_id = excluded.entry_id,
                         metadata = excluded.metadata",
                    params![id, body.entry_id, serde_json::to_string(&body.metadata)?],
                )?;
                match body.timing {
                    Some(timing) => tx.execute(
                        "INSERT INTO cheat_timing VALUES (?1, ?2)
                         ON CONFLICT(resource_id) DO UPDATE SET timing = excluded.timing",
                        params![id, serde_json::to_string(&timing)?],
                    )?,
                    None => tx.execute("DELETE FROM cheat_timing WHERE resource_id = ?1", [id])?,
                };
            }
            Record::Default => {
                let file: RecordFile<DefaultBody> = read_json(path)?;
                ensure!(file.schema_version == 1, "不支持的同步格式");
                if !entry_known(id)? {
                    return Ok(false);
                }
                match file.body.version_id {
                    Some(version) => {
                        let present = tx
                            .prepare("SELECT 1 FROM cheat_versions WHERE id = ?1")?
                            .exists([&version])?;
                        if !present {
                            return Ok(false);
                        }
                        tx.execute(
                            "INSERT INTO cheat_defaults VALUES (?1, 0, ?2)
                             ON CONFLICT(entry_id, local) DO UPDATE SET version_id = excluded.version_id",
                            params![id, version],
                        )?
                    }
                    None => tx.execute(
                        "DELETE FROM cheat_defaults WHERE entry_id = ?1 AND local = 0",
                        [id],
                    )?,
                };
            }
        }
        tx.commit()?;
        Ok(true)
    }

    fn sync_record(
        &mut self,
        kind: Record,
        id: &str,
        dir: &Path,
        report: &mut CheatSync,
    ) -> Result<()> {
        let key = match kind {
            Record::Resource => format!("resource/{id}"),
            Record::Default => format!("default/{id}"),
        };
        let remote = if dir.is_dir() {
            latest_revisions(dir)?.remove(id)
        } else {
            None
        };
        let state = self.record_state(&key)?;
        let local = self.local_body(kind, id, state.is_some())?;
        let local_hash = local.as_deref().map(digest);
        let changed = match (&state, &local_hash) {
            (_, None) => false,
            (None, Some(_)) => true,
            (Some(state), Some(hash)) => state.hash != *hash,
        };
        let remote_newer = remote
            .as_ref()
            .is_some_and(|(r, _)| state.as_ref().is_none_or(|s| s.revision < *r));
        if changed {
            let (Some(body), Some(hash)) = (local, local_hash) else {
                unreachable!()
            };
            if remote_newer {
                let (revision, path) = remote.as_ref().unwrap();
                // Both sides changed since they last agreed. Identical results need no
                // new revision; otherwise keep this device's and leave the other on Drive.
                if remote_body(kind, path).is_ok_and(|b| digest(&b) == hash) {
                    return self.save_record_state(&key, revision, &hash);
                }
                report
                    .warnings
                    .push(format!("{key} 在两台设备上都有修改，暂保留本机版本"));
            }
            let number = state.as_ref().map_or(0, |s| s.revision.number).max(
                remote.as_ref().map_or(0, |(r, _)| r.number),
            ) + 1;
            let revision = Revision {
                number,
                change_id: random_id()?,
            };
            let body: serde_json::Value = serde_json::from_slice(&body)?;
            let bytes = serde_json::to_vec(&RecordFile {
                schema_version: 1,
                base: state.map(|s| s.revision.change_id),
                body,
            })?;
            create_dir(dir)?;
            write_atomic(&dir.join(revision.filename(id)), &bytes)?;
            report.published += 1;
            return self.save_record_state(&key, &revision, &hash);
        }
        let Some((revision, path)) = remote else {
            return Ok(());
        };
        if !remote_newer {
            return Ok(());
        }
        // Moving a resource clears defaults that named it (catalog trigger). That follows
        // the received change; it is not an edit made here, so it must not be sent back.
        let cleared = match kind {
            Record::Resource => self.shared_defaults_of(id)?,
            Record::Default => Vec::new(),
        };
        if !self.apply_body(kind, id, &path)? {
            report.waiting += 1;
            return Ok(());
        }
        for entry in cleared {
            let key = format!("default/{entry}");
            if let Some(state) = self.record_state(&key)?
                && let Some(body) = self.local_body(Record::Default, &entry, true)?
            {
                self.save_record_state(&key, &state.revision, &digest(&body))?;
            }
        }
        let hash = digest(
            &self
                .local_body(kind, id, true)?
                .context("同步后找不到本机记录")?,
        );
        self.save_record_state(&key, &revision, &hash)?;
        report.received += 1;
        Ok(())
    }

    fn shared_defaults_of(&self, resource: &str) -> Result<Vec<String>> {
        Ok(self
            .0
            .prepare(
                "SELECT entry_id FROM cheat_defaults WHERE local = 0
                 AND version_id IN (SELECT id FROM cheat_versions WHERE resource_id = ?1)",
            )?
            .query_map([resource], |r| r.get(0))?
            .collect::<rusqlite::Result<_>>()?)
    }

    fn receive_versions(&mut self, exchange: &Exchange, report: &mut CheatSync) -> Result<()> {
        let local: BTreeMap<String, Kind> = self
            .cheat_resources()?
            .into_iter()
            .map(|r| (r.id, r.metadata.kind))
            .collect();
        let mut incoming = Vec::new();
        for (resource, kind) in &local {
            let dir = exchange.resources.join(resource).join("versions");
            if !dir.is_dir() {
                continue;
            }
            for file in fs::read_dir(&dir)? {
                let file = file?;
                let name = file.file_name();
                let Some(id) = name.to_str().and_then(|n| n.strip_suffix(".json")) else {
                    continue;
                };
                if !valid_id(id) || self.version_exists(id)? {
                    continue;
                }
                match read_json::<VersionRecord>(&file.path()).and_then(|record| {
                    ensure!(
                        record.schema_version == 1 && record.resource_id == *resource,
                        "版本清单与资源不符"
                    );
                    validate_synced_version(record.kind, &record.data)?;
                    Ok(record)
                }) {
                    // A version of another kind waits for the resource record that names it.
                    // Link versions stay valid after a resource gains files.
                    Ok(record) if record.kind != *kind && record.kind != Kind::Link => {
                        report.waiting += 1
                    }
                    Ok(record) => incoming.push((id.to_owned(), record)),
                    Err(error) => report.warnings.push(format!("{error:#}")),
                }
            }
        }
        // Parents first; a child whose parent has not arrived waits.
        loop {
            let before = incoming.len();
            let mut waiting = Vec::new();
            for (id, record) in incoming {
                if let Some(parent) = &record.data.parent_id
                    && !self.version_exists(parent)?
                {
                    waiting.push((id, record));
                    continue;
                }
                if let Err(error) = self.0.execute(
                    "INSERT INTO cheat_versions(id, resource_id, data, sequence)
                     VALUES (?1, ?2, ?3, ?4)",
                    params![
                        id,
                        record.resource_id,
                        serde_json::to_string(&record.data)?,
                        record.sequence
                    ],
                ) {
                    // For example a parent that belongs to another resource.
                    report.warnings.push(format!("版本 {id} · {error}"));
                    continue;
                }
                self.mark_published(&format!("version/{id}"))?;
                report.received += 1;
            }
            incoming = waiting;
            if incoming.is_empty() || incoming.len() == before {
                break;
            }
        }
        report.waiting += incoming.len();
        Ok(())
    }

    fn version_exists(&self, id: &str) -> Result<bool> {
        Ok(self
            .0
            .prepare("SELECT 1 FROM cheat_versions WHERE id = ?1")?
            .exists([id])?)
    }

    /// Verify each version's missing originals and store them together, or not at all.
    fn receive_objects(&mut self, exchange: &Exchange, report: &mut CheatSync) -> Result<()> {
        let versions: Vec<String> = self
            .0
            .prepare("SELECT data FROM cheat_versions ORDER BY rowid")?
            .query_map([], |r| r.get(0))?
            .collect::<rusqlite::Result<_>>()?;
        for raw in versions {
            let data: VersionData = serde_json::from_str(&raw)?;
            let mut missing = BTreeSet::new();
            for file in &data.files {
                if valid_object(&file.object_id) && !self.has_object(&file.object_id)? {
                    missing.insert(file.object_id.clone());
                }
            }
            if missing.is_empty() {
                continue;
            }
            let mut fetched = BTreeMap::new();
            let mut complete = true;
            for id in &missing {
                let path = exchange.objects.join(id);
                if !path.is_file() {
                    complete = false;
                    continue;
                }
                match read_limited(&path, OBJECT_LIMIT) {
                    Ok(bytes) if digest(&bytes) == *id => {
                        fetched.insert(id.clone(), bytes);
                    }
                    Ok(_) => {
                        complete = false;
                        self.0.execute(
                            "INSERT OR IGNORE INTO cheat_sync_damaged VALUES (?1)",
                            [id],
                        )?;
                        report.warnings.push(format!("原件 {id} 校验失败，等待重新同步"));
                    }
                    Err(_) => complete = false,
                }
            }
            if !complete {
                report.waiting += 1;
                continue;
            }
            let tx = self
                .0
                .transaction_with_behavior(TransactionBehavior::Immediate)?;
            for (id, bytes) in &fetched {
                tx.execute(
                    "INSERT INTO cheat_objects(id, bytes) VALUES (?1, ?2) ON CONFLICT(id) DO NOTHING",
                    params![id, bytes],
                )?;
                tx.execute("DELETE FROM cheat_sync_damaged WHERE object_id = ?1", [id])?;
                tx.execute(
                    "INSERT OR IGNORE INTO cheat_sync_published VALUES (?1)",
                    [format!("object/{id}")],
                )?;
            }
            tx.commit()?;
            report.received += 1;
        }
        Ok(())
    }
}
