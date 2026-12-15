//! Exchange cheats through the desktop Drive folder (ADR 0004).
//!
//! `GameLauncher/Cheats` holds:
//! - `Objects/<sha256>`: immutable original bytes.
//! - `Resources/<id>/versions/<version>.json`: immutable version manifests
//!   (rewritten only when the Drive copy is partial or damaged).
//! - `Resources/<id>/<id>.<rev>.<change>.json`: resource metadata, association and timing.
//! - `Defaults/<entry>.<rev>.<change>.json`: the shared default version of a game entry.
//! - `Authors/<id>.<rev>.<change>.json`: favourite authors, their notes and preference order.
//!
//! Trust, tool paths, the always-launch preference and local default overrides stay local.
//! The local database is committed first. A failed publish is retried by the next sync,
//! because the local state still differs from the last state recorded as exchanged.
use super::catalog::{Feature, Kind, Metadata, VersionData};
use super::packages::{digest, validate_synced_version};
use super::sync::{Revision, valid_id};
use super::tools::Timing;
use super::Library;
use anyhow::{Context, Result, ensure};
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

mod merge;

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

/// Version 15: merge bases, deletion markers, editable version notes and pending conflicts.
pub(super) fn migrate_merge(db: &Connection) -> Result<()> {
    db.execute_batch(
        "ALTER TABLE cheat_sync_records ADD COLUMN body TEXT;
         ALTER TABLE cheat_resources ADD COLUMN deleted INTEGER NOT NULL DEFAULT 0;
         ALTER TABLE cheat_resources ADD COLUMN touched TEXT;
         CREATE TABLE cheat_notes (
             version_id TEXT PRIMARY KEY NOT NULL REFERENCES cheat_versions(id),
             instructions TEXT NOT NULL,
             features TEXT NOT NULL
         );
         CREATE TABLE cheat_conflicts (
             record TEXT NOT NULL,
             path TEXT NOT NULL,
             candidates TEXT NOT NULL,
             PRIMARY KEY(record, path)
         );
         PRAGMA user_version = 15;",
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
    /// The change this one was made on.
    base: Option<String>,
    /// Further changes this one merged, besides `base`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    merged: Vec<String>,
    body: T,
}

/// A field both devices changed differently, waiting for the player to choose.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Pending {
    path: String,
    candidates: Vec<Value>,
}

/// A pending choice as shown to the player. `record` names what it belongs to:
/// `resource/<id>`, `note/<version>` or `default/<entry>`. `path` points at the field.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Conflict {
    pub record: String,
    pub path: String,
    pub candidates: Vec<Value>,
}

fn is_false(value: &bool) -> bool {
    !value
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct ResourceBody {
    metadata: Metadata,
    entry_id: Option<String>,
    timing: Option<Timing>,
    /// The deletion marker; it keeps devices that were offline from bringing it back.
    #[serde(default, skip_serializing_if = "is_false")]
    deleted: bool,
    /// When it was moved to the trash (Unix ms); the retention period counts from here.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    deleted_at: Option<i64>,
    /// Deleted permanently. Only the marker remains; it never comes back from the trash.
    #[serde(default, skip_serializing_if = "is_false")]
    purged: bool,
    /// Changes whenever versions or notes are added under the resource, so deleting it
    /// while another device works on its versions is a concurrent edit like any other.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    touched: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    conflicts: Vec<Pending>,
}

/// Editable notes of a version: its instructions and the hotkeys and names of its features.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct NoteBody {
    instructions: String,
    features: Vec<Feature>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    conflicts: Vec<Pending>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct DefaultBody {
    version_id: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    conflicts: Vec<Pending>,
}

/// A favourite author as exchanged. The name and homepage are fixed by the ID, so two devices
/// favouriting the same author write the same record.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct AuthorBody {
    name: String,
    homepage: String,
    website: String,
    rating: u8,
    notes: String,
    position: i64,
    #[serde(default, skip_serializing_if = "is_false")]
    deleted: bool,
}

/// Settings every device shares. Only the trash retention period so far.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct SettingsBody {
    trash_days: u32,
}

/// The one settings record. Record IDs are 32 hex digits; this is "trash" padded.
const SETTINGS_ID: &str = "74726173680000000000000000000000";

/// Favourite authors only order results, so a concurrent edit settles on the deterministic merged
/// value instead of keeping both candidates for the player. Pending markers are dropped.
fn author_body(body: Value) -> Result<AuthorBody> {
    settled(body)
}

/// Read a body whose concurrent edits settle on the deterministic merged value.
fn settled<T: DeserializeOwned>(mut body: Value) -> Result<T> {
    if let Some(object) = body.as_object_mut() {
        object.remove(merge::CONFLICTS);
    }
    Ok(serde_json::from_value(body)?)
}

#[derive(Clone, Copy)]
enum Record {
    Resource,
    Note,
    Default,
    Author,
    Settings,
}

impl Record {
    fn key(self, id: &str) -> String {
        match self {
            Record::Resource => format!("resource/{id}"),
            Record::Note => format!("note/{id}"),
            Record::Default => format!("default/{id}"),
            Record::Author => format!("author/{id}"),
            Record::Settings => format!("settings/{id}"),
        }
    }

    fn parse(key: &str) -> Option<(Self, &str)> {
        let (kind, id) = key.split_once('/')?;
        let kind = match kind {
            "resource" => Record::Resource,
            "note" => Record::Note,
            "default" => Record::Default,
            "author" => Record::Author,
            "settings" => Record::Settings,
            _ => return None,
        };
        valid_id(id).then_some((kind, id))
    }

    /// The hash version 14 stored: the body in field order, without markers or conflicts.
    fn legacy_hash(self, body: &Value) -> String {
        let bytes = match self {
            Record::Resource => serde_json::from_value::<ResourceBody>(body.clone())
                .and_then(|b| serde_json::to_vec(&b)),
            Record::Default => serde_json::from_value::<DefaultBody>(body.clone())
                .and_then(|b| serde_json::to_vec(&b)),
            Record::Note | Record::Author | Record::Settings => return String::new(),
        };
        bytes.map(|b| digest(&b)).unwrap_or_default()
    }

    /// Check a body and bring it to the form `local_body` produces, so equal states compare equal.
    fn normalize(self, body: Value) -> Result<Value> {
        Ok(match self {
            Record::Resource => serde_json::to_value(serde_json::from_value::<ResourceBody>(body)?)?,
            Record::Note => serde_json::to_value(serde_json::from_value::<NoteBody>(body)?)?,
            Record::Default => serde_json::to_value(serde_json::from_value::<DefaultBody>(body)?)?,
            Record::Author => serde_json::to_value(author_body(body)?)?,
            Record::Settings => serde_json::to_value(settled::<SettingsBody>(body)?)?,
        })
    }
}

/// One revision file of a record.
struct Change {
    revision: Revision,
    parents: Vec<String>,
    body: Value,
}

/// Every readable revision of one record, by change ID.
#[derive(Default)]
struct History(BTreeMap<String, Change>);

impl History {
    /// Read every record in `dir`, grouped by record ID. Unreadable files (a partial
    /// download) are left out; anything built on them waits until they arrive.
    fn read(dir: &Path) -> Result<BTreeMap<String, History>> {
        let mut found = BTreeMap::<String, History>::new();
        if !dir.is_dir() {
            return Ok(found);
        }
        for file in fs::read_dir(dir)? {
            let file = file?;
            if !file.file_type()?.is_file() {
                continue;
            }
            let name = file.file_name();
            let Some((id, revision)) = name.to_str().and_then(Revision::parse) else {
                continue;
            };
            let Ok(record) = read_json::<RecordFile<Value>>(&file.path()) else {
                continue;
            };
            if record.schema_version != 1 {
                continue;
            }
            let parents = record.base.into_iter().chain(record.merged).collect();
            found.entry(id.to_owned()).or_default().0.insert(
                revision.change_id.clone(),
                Change {
                    revision,
                    parents,
                    body: record.body,
                },
            );
        }
        Ok(found)
    }

    /// `change` and everything it was built on.
    fn ancestors(&self, change: Option<&str>) -> BTreeSet<String> {
        let mut seen = BTreeSet::new();
        let mut stack: Vec<String> = change.into_iter().map(Into::into).collect();
        while let Some(id) = stack.pop() {
            if !seen.insert(id.clone()) {
                continue;
            }
            if let Some(found) = self.0.get(&id) {
                stack.extend(found.parents.iter().cloned());
            }
        }
        seen
    }

    /// Changes nothing else was built on, oldest first.
    fn heads(&self) -> Vec<&Change> {
        let built_on: BTreeSet<&String> = self.0.values().flat_map(|c| &c.parents).collect();
        let mut heads: Vec<&Change> = self
            .0
            .values()
            .filter(|c| !built_on.contains(&c.revision.change_id))
            .collect();
        heads.sort_by(|a, b| a.revision.cmp(&b.revision));
        heads
    }

    /// The nearest change in `known` that `head` was built on. `Err` when part of its
    /// history has not arrived yet; `Ok(None)` when the two share no history at all.
    fn common(&self, head: &Change, known: &BTreeSet<String>) -> Result<Option<String>, ()> {
        let mut queue = std::collections::VecDeque::from(head.parents.clone());
        let mut seen = BTreeSet::new();
        let mut incomplete = false;
        while let Some(id) = queue.pop_front() {
            if !seen.insert(id.clone()) {
                continue;
            }
            if known.contains(&id) {
                return Ok(Some(id));
            }
            match self.0.get(&id) {
                Some(change) => queue.extend(change.parents.iter().cloned()),
                None => incomplete = true,
            }
        }
        if incomplete { Err(()) } else { Ok(None) }
    }

    fn latest_number(&self) -> i64 {
        self.0.values().map(|c| c.revision.number).max().unwrap_or(0)
    }
}

struct Exchange {
    objects: PathBuf,
    resources: PathBuf,
    defaults: PathBuf,
    authors: PathBuf,
    settings: PathBuf,
}

struct RecordState {
    revision: Revision,
    hash: String,
    /// The body as last exchanged: the local side's base for the next merge.
    body: Option<Value>,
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
        self.sync_cheats_at(folder, super::trash::now_ms())
    }

    /// `sync_cheats` with the trash retention period measured at `now_unix_ms`, so a
    /// simulated clock can show what a device returning after the period does.
    pub fn sync_cheats_at(&mut self, folder: &Path, now_unix_ms: i64) -> Result<CheatSync> {
        ensure!(folder.is_dir(), "无法访问同步目录 {}", folder.display());
        let root = folder.join("Cheats");
        let exchange = Exchange {
            objects: root.join("Objects"),
            resources: root.join("Resources"),
            defaults: root.join("Defaults"),
            authors: root.join("Authors"),
            settings: root.join("Settings"),
        };
        for dir in [
            &exchange.objects,
            &exchange.resources,
            &exchange.defaults,
            &exchange.authors,
            &exchange.settings,
        ] {
            create_dir(dir)?;
        }
        let mut report = CheatSync::default();
        // The shared retention period first; it decides what expires after the merge below.
        let history = History::read(&exchange.settings)?
            .remove(SETTINGS_ID)
            .unwrap_or_default();
        if let Err(error) = self.sync_record(
            Record::Settings,
            SETTINGS_ID,
            &exchange.settings,
            &history,
            &mut report,
        ) {
            report.warnings.push(format!("回收站设置 · {error:#}"));
        }
        // Versions and notes made here and not yet exchanged count as edits of their
        // resource, so a deletion from another device does not hide them.
        self.touch_edited()?;
        // Content before manifests before records, so a reader rarely waits.
        self.publish_objects(&exchange, &mut report)?;
        self.publish_versions(&exchange, &mut report)?;

        let mut resources: BTreeSet<String> = self.all_resource_ids()?.into_iter().collect();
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
            let result = History::read(&dir).and_then(|mut found| {
                let history = found.remove(id).unwrap_or_default();
                self.sync_record(Record::Resource, id, &dir, &history, &mut report)
            });
            if let Err(error) = result {
                report.warnings.push(format!("资源 {id} · {error:#}"));
            }
        }
        // Expire only after taking the other devices' changes: one may have restored it.
        // The permanent deletion is sent with the next sync.
        if let Err(error) = self.purge_expired_cheats(now_unix_ms) {
            report.warnings.push(format!("回收站到期清理 · {error:#}"));
        }
        self.receive_versions(&exchange, &mut report)?;
        self.receive_objects(&exchange, &mut report)?;

        // Version notes live beside their resource and need the version to have arrived.
        let purged = self.purged_resources()?;
        for resource in &resources {
            let dir = exchange.resources.join(resource).join("notes");
            if purged.contains(resource) {
                continue;
            }
            let mut histories = History::read(&dir)?;
            let mut versions: BTreeSet<String> = self
                .0
                .prepare(
                    "SELECT n.version_id FROM cheat_notes n
                     JOIN cheat_versions v ON v.id = n.version_id WHERE v.resource_id = ?1",
                )?
                .query_map([resource], |r| r.get(0))?
                .collect::<rusqlite::Result<_>>()?;
            versions.extend(histories.keys().cloned());
            for version in &versions {
                let history = histories.remove(version).unwrap_or_default();
                if let Err(error) =
                    self.sync_record(Record::Note, version, &dir, &history, &mut report)
                {
                    report.warnings.push(format!("版本说明 {version} · {error:#}"));
                }
            }
        }

        let mut histories = History::read(&exchange.defaults)?;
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
        defaults.extend(histories.keys().cloned());
        for entry in &defaults {
            let history = histories.remove(entry).unwrap_or_default();
            if let Err(error) = self.sync_record(
                Record::Default,
                entry,
                &exchange.defaults,
                &history,
                &mut report,
            ) {
                report.warnings.push(format!("默认版本 {entry} · {error:#}"));
            }
        }

        // Favourite authors are independent of resources and defaults: they only order results
        // and fill the Agent prompt, so nothing here waits for a game or a version.
        let mut histories = History::read(&exchange.authors)?;
        let mut authors: BTreeSet<String> = {
            let mut query = self.0.prepare(
                "SELECT id FROM cheat_authors UNION SELECT substr(key, length('author/') + 1)
                          FROM cheat_sync_records WHERE key LIKE 'author/%'",
            )?;
            query
                .query_map([], |r| r.get(0))?
                .collect::<rusqlite::Result<_>>()?
        };
        authors.extend(histories.keys().cloned());
        for author in &authors {
            let history = histories.remove(author).unwrap_or_default();
            if let Err(error) = self.sync_record(
                Record::Author,
                author,
                &exchange.authors,
                &history,
                &mut report,
            ) {
                report.warnings.push(format!("收藏作者 {author} · {error:#}"));
            }
        }
        if let Err(error) = self.clean_drive(&exchange) {
            report.warnings.push(format!("清理回收内容 · {error:#}"));
        }
        Ok(report)
    }

    fn purged_resources(&self) -> Result<BTreeSet<String>> {
        Ok(self
            .0
            .prepare("SELECT id FROM cheat_resources WHERE purged = 1")?
            .query_map([], |r| r.get(0))?
            .collect::<rusqlite::Result<_>>()?)
    }

    /// Remove from Drive what permanently deleted resources no longer need: their version
    /// manifests and notes, and originals this device reclaimed that no manifest on Drive lists.
    /// Their resource records stay as the deletion marker.
    fn clean_drive(&self, exchange: &Exchange) -> Result<()> {
        for resource in self.purged_resources()? {
            for sub in ["versions", "notes"] {
                let dir = exchange.resources.join(&resource).join(sub);
                if dir.is_dir() {
                    fs::remove_dir_all(&dir)
                        .with_context(|| format!("无法删除 {}", dir.display()))?;
                }
            }
        }
        let freed: Vec<String> = self
            .0
            .prepare("SELECT object_id FROM cheat_sync_freed")?
            .query_map([], |r| r.get(0))?
            .collect::<rusqlite::Result<_>>()?;
        if freed.is_empty() {
            return Ok(());
        }
        // Every original a manifest on Drive lists. A manifest that cannot be read yet may be
        // a partial download, so nothing is removed until all of them can be.
        let mut listed = BTreeSet::new();
        for dir in fs::read_dir(&exchange.resources)? {
            let versions = dir?.path().join("versions");
            if !versions.is_dir() {
                continue;
            }
            for file in fs::read_dir(&versions)? {
                let path = file?.path();
                if path.extension().is_none_or(|e| e != "json") {
                    continue;
                }
                let record: VersionRecord = read_json(&path)?;
                listed.extend(record.data.files.into_iter().map(|f| f.object_id));
            }
        }
        for object in freed {
            if valid_object(&object) && !listed.contains(&object) && !self.has_object(&object)? {
                let path = exchange.objects.join(&object);
                if path.is_file() {
                    fs::remove_file(&path)
                        .with_context(|| format!("无法删除 {}", path.display()))?;
                }
            }
            self.0
                .execute("DELETE FROM cheat_sync_freed WHERE object_id = ?1", [&object])?;
        }
        Ok(())
    }

    /// Every resource, including those marked deleted: their markers still travel.
    fn all_resource_ids(&self) -> Result<Vec<String>> {
        Ok(self
            .0
            .prepare("SELECT id FROM cheat_resources ORDER BY rowid")?
            .query_map([], |r| r.get(0))?
            .collect::<rusqlite::Result<_>>()?)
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
        // Versions a permanently deleted resource keeps for history stay on this device only.
        let objects: Vec<(String, u64)> = self
            .0
            .prepare(
                "SELECT id, length(bytes) FROM cheat_objects WHERE id IN (
                     SELECT json_extract(f.value, '$.object_id')
                     FROM cheat_versions v JOIN cheat_resources r ON r.id = v.resource_id,
                          json_each(v.data, '$.files') f
                     WHERE r.purged = 0)",
            )?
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
                 JOIN cheat_resources r ON r.id = v.resource_id WHERE r.purged = 0
                 ORDER BY v.sequence, v.id",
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
        let row: Option<(i64, String, String, Option<String>)> = self
            .0
            .query_row(
                "SELECT revision, change_id, hash, body FROM cheat_sync_records WHERE key = ?1",
                [key],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )
            .optional()?;
        Ok(row.map(|(number, change_id, hash, body)| RecordState {
            revision: Revision { number, change_id },
            hash,
            body: body.and_then(|b| serde_json::from_str(&b).ok()),
        }))
    }

    fn save_record_state(&self, key: &str, revision: &Revision, body: &Value) -> Result<()> {
        let text = body.to_string();
        // Kept in the form version 14 wrote, so the column means the same to every version.
        let hash = Record::parse(key).map_or_else(String::new, |(kind, _)| kind.legacy_hash(body));
        self.0.execute(
            "INSERT INTO cheat_sync_records(key, revision, change_id, hash, body)
             VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(key) DO UPDATE SET revision = excluded.revision,
                 change_id = excluded.change_id, hash = excluded.hash, body = excluded.body",
            params![key, revision.number, revision.change_id, hash, text],
        )?;
        Ok(())
    }

    fn pending(&self, key: &str) -> Result<Vec<Pending>> {
        self.0
            .prepare("SELECT path, candidates FROM cheat_conflicts WHERE record = ?1 ORDER BY path")?
            .query_map([key], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?
            .map(|row| {
                let (path, candidates) = row?;
                Ok(Pending {
                    path,
                    candidates: serde_json::from_str(&candidates)?,
                })
            })
            .collect()
    }

    /// The exchanged form of the local state, or None when there is nothing to share.
    fn local_body(&self, kind: Record, id: &str, known: bool) -> Result<Option<Value>> {
        let conflicts = self.pending(&kind.key(id))?;
        let body = match kind {
            Record::Resource => {
                type Row = (Option<String>, String, bool, Option<String>, Option<i64>, bool);
                let row: Option<Row> = self
                    .0
                    .query_row(
                        "SELECT entry_id, metadata, deleted, touched, deleted_unix_ms, purged
                         FROM cheat_resources WHERE id = ?1",
                        [id],
                        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?)),
                    )
                    .optional()?;
                let Some((entry_id, metadata, deleted, touched, deleted_at, purged)) = row else {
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
                serde_json::to_value(ResourceBody {
                    metadata: serde_json::from_str(&metadata)?,
                    entry_id,
                    timing: timing.map(|t| serde_json::from_str(&t)).transpose()?,
                    deleted,
                    deleted_at,
                    purged,
                    touched,
                    conflicts,
                })?
            }
            Record::Settings => {
                let days: Option<u32> = self
                    .0
                    .query_row("SELECT days FROM cheat_trash_settings WHERE id = 1", [], |r| {
                        r.get(0)
                    })
                    .optional()?;
                let Some(trash_days) = days else {
                    return Ok(None);
                };
                serde_json::to_value(SettingsBody { trash_days })?
            }
            Record::Note => {
                let row: Option<(String, String)> = self
                    .0
                    .query_row(
                        "SELECT instructions, features FROM cheat_notes WHERE version_id = ?1",
                        [id],
                        |r| Ok((r.get(0)?, r.get(1)?)),
                    )
                    .optional()?;
                let Some((instructions, features)) = row else {
                    return Ok(None);
                };
                serde_json::to_value(NoteBody {
                    instructions,
                    features: serde_json::from_str(&features)?,
                    conflicts,
                })?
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
                if version_id.is_none() && conflicts.is_empty() && !known {
                    return Ok(None);
                }
                serde_json::to_value(DefaultBody {
                    version_id,
                    conflicts,
                })?
            }
            Record::Author => {
                let row: Option<(String, String, String, u8, String, i64, bool)> = self
                    .0
                    .query_row(
                        "SELECT name, homepage, website, rating, notes, position, deleted
                         FROM cheat_authors WHERE id = ?1",
                        [id],
                        |r| {
                            Ok((
                                r.get(0)?,
                                r.get(1)?,
                                r.get(2)?,
                                r.get(3)?,
                                r.get(4)?,
                                r.get(5)?,
                                r.get(6)?,
                            ))
                        },
                    )
                    .optional()?;
                let Some((name, homepage, website, rating, notes, position, deleted)) = row
                else {
                    return Ok(None);
                };
                serde_json::to_value(AuthorBody {
                    name,
                    homepage,
                    website,
                    rating,
                    notes,
                    position,
                    deleted,
                })?
            }
        };
        Ok(Some(body))
    }

    /// Store a merged or chosen body. Returns false when it must wait for something to arrive.
    fn apply_body(&mut self, kind: Record, id: &str, body: &Value) -> Result<bool> {
        let key = kind.key(id);
        let tx = self
            .0
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let entry_known = |entry: &str| -> rusqlite::Result<bool> {
            tx.prepare("SELECT 1 FROM entry_revisions WHERE entry_id = ?1")?
                .exists([entry])
        };
        // A permanent deletion reclaims after the pending choices are stored, so what they
        // name is kept.
        let mut reclaim = false;
        let conflicts = match kind {
            Record::Resource => {
                let mut body: ResourceBody = serde_json::from_value(body.clone())?;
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
                // A deletion from a device without times starts its period on arrival.
                if body.deleted && body.deleted_at.is_none() {
                    body.deleted_at = Some(super::trash::now_ms());
                }
                let purged = body.deleted && body.purged;
                tx.execute(
                    "INSERT INTO cheat_resources(id, entry_id, metadata, deleted, touched,
                         deleted_unix_ms, purged)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
                     ON CONFLICT(id) DO UPDATE SET entry_id = excluded.entry_id,
                         metadata = excluded.metadata, deleted = excluded.deleted,
                         touched = excluded.touched, deleted_unix_ms = excluded.deleted_unix_ms,
                         purged = excluded.purged",
                    params![
                        id,
                        body.entry_id,
                        serde_json::to_string(&body.metadata)?,
                        body.deleted,
                        body.touched,
                        body.deleted_at,
                        purged
                    ],
                )?;
                match body.timing {
                    Some(timing) => tx.execute(
                        "INSERT INTO cheat_timing VALUES (?1, ?2)
                         ON CONFLICT(resource_id) DO UPDATE SET timing = excluded.timing",
                        params![id, serde_json::to_string(&timing)?],
                    )?,
                    None => tx.execute("DELETE FROM cheat_timing WHERE resource_id = ?1", [id])?,
                };
                reclaim = purged;
                body.conflicts
            }
            Record::Settings => {
                let body: SettingsBody = settled(body.clone())?;
                super::trash::valid_days(body.trash_days)?;
                tx.execute(
                    "INSERT INTO cheat_trash_settings VALUES (1, ?1)
                     ON CONFLICT(id) DO UPDATE SET days = excluded.days",
                    [body.trash_days],
                )?;
                Vec::new()
            }
            Record::Note => {
                let body: NoteBody = serde_json::from_value(body.clone())?;
                let data: Option<String> = tx
                    .query_row("SELECT data FROM cheat_versions WHERE id = ?1", [id], |r| {
                        r.get(0)
                    })
                    .optional()?;
                let Some(data) = data else {
                    return Ok(false);
                };
                let data: VersionData = serde_json::from_str(&data)?;
                ensure!(body.features.len() == data.features.len(), "说明与版本的功能不符");
                tx.execute(
                    "INSERT INTO cheat_notes VALUES (?1, ?2, ?3)
                     ON CONFLICT(version_id) DO UPDATE SET instructions = excluded.instructions,
                         features = excluded.features",
                    params![id, body.instructions, serde_json::to_string(&body.features)?],
                )?;
                body.conflicts
            }
            Record::Default => {
                let body: DefaultBody = serde_json::from_value(body.clone())?;
                if !entry_known(id)? {
                    return Ok(false);
                }
                match &body.version_id {
                    Some(version) => {
                        let present = tx
                            .prepare("SELECT 1 FROM cheat_versions WHERE id = ?1")?
                            .exists([version])?;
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
                body.conflicts
            }
            Record::Author => {
                let body = author_body(body.clone())?;
                ensure!(!body.name.trim().is_empty(), "收藏作者缺少名称");
                ensure!(body.rating <= 5, "收藏作者的评价超出范围");
                // The ID is the identity, so a record cannot rename or repoint an author.
                ensure!(
                    super::authors::author_id(&body.name, &body.homepage) == id,
                    "收藏作者与 ID 不符"
                );
                tx.execute(
                    "INSERT INTO cheat_authors(id, name, homepage, website, rating, notes, position, deleted)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
                     ON CONFLICT(id) DO UPDATE SET name = excluded.name,
                         homepage = excluded.homepage, website = excluded.website,
                         rating = excluded.rating, notes = excluded.notes,
                         position = excluded.position, deleted = excluded.deleted",
                    params![
                        id,
                        body.name,
                        body.homepage,
                        body.website,
                        body.rating,
                        body.notes,
                        body.position,
                        body.deleted
                    ],
                )?;
                Vec::new()
            }
        };
        tx.execute("DELETE FROM cheat_conflicts WHERE record = ?1", [&key])?;
        for conflict in conflicts {
            tx.execute(
                "INSERT INTO cheat_conflicts VALUES (?1, ?2, ?3)",
                params![key, conflict.path, serde_json::to_string(&conflict.candidates)?],
            )?;
        }
        if reclaim {
            super::trash::reclaim(&tx, id)?;
        }
        tx.commit()?;
        Ok(true)
    }

    /// Bring one record up to date with Drive: merge every change this device has not seen
    /// into the local state against their common base, store the result, and publish it
    /// unless a change on Drive already says the same.
    fn sync_record(
        &mut self,
        kind: Record,
        id: &str,
        dir: &Path,
        history: &History,
        report: &mut CheatSync,
    ) -> Result<()> {
        let key = kind.key(id);
        let state = self.record_state(&key)?;
        let local = self.local_body(kind, id, state.is_some())?;
        let state_change = state.as_ref().map(|s| s.revision.change_id.as_str());
        let stored = |change: &str| -> Value {
            history
                .0
                .get(change)
                .and_then(|c| kind.normalize(c.body.clone()).ok())
                .unwrap_or(Value::Null)
        };
        // What every device starts from before any change: a note starts as collected.
        let origin = self.origin(kind, id)?;
        // Records exchanged before version 15 kept only a hash. Their Drive file is the base;
        // without it, the local state is the base only if its hash shows it is unchanged.
        let base = match &state {
            None => origin.clone(),
            Some(state) => state.body.clone().unwrap_or_else(|| {
                let stored = stored(&state.revision.change_id);
                match &local {
                    Some(local) if stored.is_null() && kind.legacy_hash(local) == state.hash => {
                        local.clone()
                    }
                    _ => stored,
                }
            }),
        };
        let mut known = history.ancestors(state_change);
        // A change that says exactly what this device last exchanged is as good as seen,
        // for example the mirror image of a merge this device made itself.
        if !base.is_null() {
            for change in history.0.values() {
                if !known.contains(&change.revision.change_id)
                    && kind.normalize(change.body.clone()).is_ok_and(|b| b == base)
                {
                    known.extend(history.ancestors(Some(&change.revision.change_id)));
                }
            }
        }
        let mut current = local.clone().unwrap_or_else(|| origin.clone());
        let mut merged = Vec::new();
        for head in history.heads() {
            if known.contains(&head.revision.change_id) {
                continue;
            }
            let remote = match kind.normalize(head.body.clone()) {
                Ok(body) => body,
                Err(error) => {
                    report.warnings.push(format!("{key} · {error:#}"));
                    continue;
                }
            };
            let ancestor = match history.common(head, &known) {
                Err(()) => {
                    report.waiting += 1;
                    return Ok(());
                }
                Ok(None) => origin.clone(),
                Ok(Some(change)) if Some(change.as_str()) == state_change => base.clone(),
                Ok(Some(change)) => stored(&change),
            };
            current = merge::merge(&ancestor, &current, &remote);
            // `current` now contains this head, so later heads can merge against its history.
            known.extend(history.ancestors(Some(&head.revision.change_id)));
            merged.push((head, remote));
        }
        // Heads this device counts as seen but did not build on: name them in the next
        // change so they stop being heads, or another device would merge them again.
        let seen: Vec<String> = history
            .heads()
            .into_iter()
            .map(|h| h.revision.change_id.clone())
            .filter(|c| {
                known.contains(c)
                    && Some(c.as_str()) != state_change
                    && !merged.iter().any(|(h, _)| &h.revision.change_id == c)
            })
            .collect();
        if merged.is_empty() {
            if local.is_none() || current == base {
                return Ok(());
            }
            return self.publish_record(kind, id, dir, history, state, seen, &current, report);
        }
        if current.is_null() {
            return Ok(());
        }
        if local.as_ref() != Some(&current) {
            // Moving a resource clears defaults that named it (catalog trigger). That follows
            // the received change; it is not an edit made here, so it must not be sent back.
            let cleared = match kind {
                Record::Resource => self.shared_defaults_of(id)?,
                _ => Vec::new(),
            };
            if !self.apply_body(kind, id, &current)? {
                report.waiting += 1;
                return Ok(());
            }
            for entry in cleared {
                let key = Record::Default.key(&entry);
                if let Some(state) = self.record_state(&key)?
                    && let Some(body) = self.local_body(Record::Default, &entry, true)?
                {
                    self.save_record_state(&key, &state.revision, &body)?;
                }
            }
            current = self
                .local_body(kind, id, true)?
                .context("同步后找不到本机记录")?;
            report.received += 1;
        }
        // A change on Drive that already says the same is adopted, so repeated or mirrored
        // merges settle instead of writing new revisions back and forth.
        if let Some((head, _)) = merged.iter().rev().find(|(_, body)| *body == current) {
            return self.save_record_state(&key, &head.revision, &current);
        }
        let parents = merged
            .iter()
            .map(|(head, _)| head.revision.change_id.clone())
            .chain(seen)
            .collect();
        self.publish_record(kind, id, dir, history, state, parents, &current, report)
    }

    #[allow(clippy::too_many_arguments)]
    fn publish_record(
        &self,
        kind: Record,
        id: &str,
        dir: &Path,
        history: &History,
        state: Option<RecordState>,
        merged: Vec<String>,
        body: &Value,
        report: &mut CheatSync,
    ) -> Result<()> {
        let number = history
            .latest_number()
            .max(state.as_ref().map_or(0, |s| s.revision.number))
            + 1;
        let revision = Revision {
            number,
            change_id: random_id()?,
        };
        let bytes = serde_json::to_vec(&RecordFile {
            schema_version: 1,
            base: state.map(|s| s.revision.change_id),
            merged,
            body,
        })?;
        create_dir(dir)?;
        write_atomic(&dir.join(revision.filename(id)), &bytes)?;
        report.published += 1;
        self.save_record_state(&kind.key(id), &revision, body)
    }

    /// The body a record has before anyone changes it: notes start from the manifest.
    fn origin(&self, kind: Record, id: &str) -> Result<Value> {
        if !matches!(kind, Record::Note) {
            return Ok(Value::Null);
        }
        let data: Option<String> = self
            .0
            .query_row("SELECT data FROM cheat_versions WHERE id = ?1", [id], |r| r.get(0))
            .optional()?;
        let Some(data) = data else {
            return Ok(Value::Null);
        };
        let data: VersionData = serde_json::from_str(&data)?;
        Ok(serde_json::to_value(NoteBody {
            instructions: data.instructions,
            features: data.features,
            conflicts: Vec::new(),
        })?)
    }

    /// Mark resources that gained versions or note edits here since the last exchange.
    fn touch_edited(&self) -> Result<()> {
        let mut edited: BTreeSet<String> = self
            .0
            .prepare(
                "SELECT DISTINCT resource_id FROM cheat_versions
                 WHERE 'version/' || id NOT IN (SELECT item FROM cheat_sync_published)",
            )?
            .query_map([], |r| r.get(0))?
            .collect::<rusqlite::Result<_>>()?;
        let notes: Vec<(String, String)> = self
            .0
            .prepare(
                "SELECT n.version_id, v.resource_id FROM cheat_notes n
                 JOIN cheat_versions v ON v.id = n.version_id",
            )?
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?;
        for (version, resource) in notes {
            let state = self.record_state(&Record::Note.key(&version))?;
            let local = self.local_body(Record::Note, &version, true)?;
            if state.and_then(|s| s.body) != local {
                edited.insert(resource);
            }
        }
        for resource in edited {
            self.0.execute(
                "UPDATE cheat_resources SET touched = ?2 WHERE id = ?1 AND deleted = 0",
                params![resource, format!("{:016x}-{}", unix_ms(), random_id()?)],
            )?;
        }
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
        let mut local = BTreeMap::<String, Kind>::new();
        let purged = self.purged_resources()?;
        for id in self.all_resource_ids()?.into_iter().filter(|id| !purged.contains(id)) {
            let metadata: String = self.0.query_row(
                "SELECT metadata FROM cheat_resources WHERE id = ?1",
                [&id],
                |r| r.get(0),
            )?;
            local.insert(id, serde_json::from_str::<Metadata>(&metadata)?.kind);
        }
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

/// Set the field at a JSON pointer, adding it to its object when absent.
fn set_field(body: &mut Value, path: &str, value: Value) -> Result<()> {
    let (parent, last) = path.rsplit_once('/').context("无效的字段")?;
    match body.pointer_mut(parent).context("找不到字段")? {
        Value::Object(object) => {
            object.insert(last.to_owned(), value);
        }
        Value::Array(items) => {
            let index: usize = last.parse()?;
            *items.get_mut(index).context("找不到字段")? = value;
        }
        _ => anyhow::bail!("找不到字段"),
    }
    Ok(())
}

impl Library {
    /// Mark a resource deleted. It disappears here, and the marker travels so devices that
    /// were offline do not bring it back. Originals and history are kept.
    pub fn delete_cheat(&mut self, resource: &str) -> Result<()> {
        ensure!(
            self.0.execute(
                "UPDATE cheat_resources SET deleted = 1, deleted_unix_ms = ?2
                 WHERE id = ?1 AND deleted = 0",
                params![resource, super::trash::now_ms()],
            )? == 1,
            "找不到资源"
        );
        Ok(())
    }

    /// Edit a version's instructions and the names, hotkeys and notes of its features.
    /// The manifest and originals stay as collected, so local trust is unaffected.
    pub fn edit_cheat_notes(
        &mut self,
        version: &str,
        instructions: &str,
        features: &[Feature],
    ) -> Result<()> {
        let data: String = self
            .0
            .query_row("SELECT data FROM cheat_versions WHERE id = ?1", [version], |r| {
                r.get(0)
            })
            .optional()?
            .context("找不到版本")?;
        let data: VersionData = serde_json::from_str(&data)?;
        ensure!(
            features.len() == data.features.len(),
            "只能修改已有功能的说明与快捷键"
        );
        self.0.execute(
            "INSERT INTO cheat_notes VALUES (?1, ?2, ?3)
             ON CONFLICT(version_id) DO UPDATE SET instructions = excluded.instructions,
                 features = excluded.features",
            params![version, instructions, serde_json::to_string(features)?],
        )?;
        Ok(())
    }

    /// Fields two devices changed differently, each keeping both values until chosen.
    pub fn cheat_conflicts(&self) -> Result<Vec<Conflict>> {
        self.0
            .prepare("SELECT record, path, candidates FROM cheat_conflicts ORDER BY record, path")?
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get::<_, String>(2)?)))?
            .map(|row| {
                let (record, path, candidates) = row?;
                Ok(Conflict {
                    record,
                    path,
                    candidates: serde_json::from_str(&candidates)?,
                })
            })
            .collect()
    }

    /// Keep candidate `choice` of a pending conflict. The choice travels with the next sync.
    pub fn resolve_cheat_conflict(&mut self, record: &str, path: &str, choice: usize) -> Result<()> {
        let (kind, id) = Record::parse(record).context("找不到待裁决项")?;
        let mut body = self.local_body(kind, id, true)?.context("找不到待裁决项")?;
        let conflicts = body
            .get_mut(merge::CONFLICTS)
            .and_then(Value::as_array_mut)
            .context("找不到待裁决项")?;
        let index = conflicts
            .iter()
            .position(|c| c["path"] == path)
            .context("找不到待裁决项")?;
        let chosen = conflicts[index]["candidates"]
            .get(choice)
            .cloned()
            .context("无效的选择")?;
        conflicts.remove(index);
        // Deleting settles every other pending choice of the resource too.
        if path == "/deleted" && chosen == Value::Bool(true) {
            conflicts.clear();
        }
        set_field(&mut body, path, chosen)?;
        ensure!(self.apply_body(kind, id, &body)?, "所选内容尚未同步完成");
        Ok(())
    }
}

fn unix_ms() -> u128 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis())
}
