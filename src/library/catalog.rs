use super::Library;
use anyhow::{Result, ensure};
use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};

pub(super) fn migrate(db: &Connection) -> Result<()> {
    db.execute_batch(
        "CREATE TABLE cheat_resources (
            id TEXT PRIMARY KEY NOT NULL DEFAULT (lower(hex(randomblob(16)))),
            entry_id TEXT REFERENCES entry_revisions(entry_id) ON DELETE SET NULL,
            metadata TEXT NOT NULL
         );
         CREATE TABLE cheat_versions (
            id TEXT PRIMARY KEY NOT NULL DEFAULT (lower(hex(randomblob(16)))),
            resource_id TEXT NOT NULL REFERENCES cheat_resources(id),
            data TEXT NOT NULL,
            parent_id TEXT GENERATED ALWAYS AS (json_extract(data, '$.parent_id')),
            UNIQUE(resource_id, id),
            FOREIGN KEY(resource_id, parent_id) REFERENCES cheat_versions(resource_id, id)
         );
         CREATE TABLE cheat_defaults (
            entry_id TEXT NOT NULL REFERENCES entry_revisions(entry_id) ON DELETE CASCADE,
            local INTEGER NOT NULL CHECK(local IN (0,1)),
            version_id TEXT NOT NULL REFERENCES cheat_versions(id),
            PRIMARY KEY(entry_id, local)
         );
         CREATE TRIGGER clear_cheat_defaults BEFORE UPDATE OF entry_id ON cheat_resources
         WHEN old.entry_id IS NOT new.entry_id
         BEGIN
            DELETE FROM cheat_defaults WHERE entry_id = old.entry_id
              AND version_id IN (SELECT id FROM cheat_versions WHERE resource_id = old.id);
         END;
         CREATE TRIGGER detach_merged_cheats AFTER INSERT ON entry_links
         BEGIN
            UPDATE cheat_resources SET entry_id = NULL
            WHERE entry_id = (SELECT entry_id FROM entry_revisions WHERE game_id = new.source_id);
         END;
         PRAGMA user_version = 8;",
    )?;
    Ok(())
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Ct,
    Trainer,
    Text,
    #[default]
    Link,
}

/// Whether the source link still leads to the resource, as last reported by the player or an
/// Agent. Says nothing about compatibility.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SourceStatus {
    #[default]
    Unknown,
    Reachable,
    LoginRequired,
    /// Temporarily unreachable.
    Unreachable,
    Dead,
}

impl SourceStatus {
    pub fn is_unknown(&self) -> bool {
        *self == Self::Unknown
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Metadata {
    pub name: String,
    pub kind: Kind,
    pub author: String,
    pub author_url: String,
    pub source_url: String,
    /// Omitted while unknown, so records written before it existed keep their bytes.
    #[serde(default, skip_serializing_if = "SourceStatus::is_unknown")]
    pub source_status: SourceStatus,
    pub original_name: String,
    pub notes: String,
    pub tags: Vec<String>,
}

pub struct Resource {
    pub id: String,
    pub entry_id: Option<String>,
    pub metadata: Metadata,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FileRef {
    pub path: String,
    pub object_id: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Feature {
    pub original: String,
    pub zh: String,
    pub hotkey: String,
    pub note: String,
    pub source: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TextEntry {
    pub category: String,
    pub name: String,
    pub content: String,
    pub usage: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct VersionData {
    #[serde(default)]
    pub imported_metadata: Option<Metadata>,
    #[serde(default)]
    pub game_name: String,
    #[serde(default)]
    pub readme: Option<String>,
    pub release: String,
    pub game_version: String,
    pub channel: String,
    pub evidence: String,
    pub files: Vec<FileRef>,
    #[serde(rename = "entry")]
    pub entry_path: Option<String>,
    pub instructions: String,
    pub features: Vec<Feature>,
    #[serde(rename = "entries")]
    pub text_entries: Vec<TextEntry>,
    pub parent_id: Option<String>,
    pub personal: bool,
}

#[derive(Serialize)]
pub struct Version {
    pub id: String,
    pub data: VersionData,
}

#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Scope {
    Shared,
    Local,
}

/// Version IDs uniquely identify both the release and its owning resource.
#[derive(Default, Debug, PartialEq, Serialize)]
pub struct Defaults {
    pub shared: Option<String>,
    pub local: Option<String>,
}

impl Defaults {
    pub fn effective(&self) -> Option<&str> {
        self.local.as_deref().or(self.shared.as_deref())
    }
}

impl Library {
    pub(super) fn cheat_entry(db: &Connection, game: Option<i64>) -> Result<Option<String>> {
        let Some(game) = game else { return Ok(None) };
        Ok(Some(db.query_row(
            "SELECT entry_id FROM entry_revisions WHERE game_id = ?1
             AND game_id NOT IN (SELECT source_id FROM entry_links)",
            [game],
            |row| row.get(0),
        )?))
    }

    pub fn associate_cheat(&mut self, resource: &str, game: Option<i64>) -> Result<()> {
        let tx = self.0.transaction()?;
        let entry = Self::cheat_entry(&tx, game)?;
        ensure!(
            tx.execute(
                "UPDATE cheat_resources SET entry_id = ?2 WHERE id = ?1",
                params![resource, entry],
            )? == 1,
            "找不到资源"
        );
        tx.commit()?;
        Ok(())
    }

    /// Called when removing an entry, never on archive or installation changes.
    pub fn detach_game_cheats(&mut self, game: i64) -> Result<()> {
        self.0.execute(
            "UPDATE cheat_resources SET entry_id = NULL WHERE entry_id = ?1",
            [self.shared_entry_id(game)?],
        )?;
        Ok(())
    }

    pub fn set_cheat_default(
        &mut self,
        game: i64,
        scope: Scope,
        version: Option<&str>,
    ) -> Result<()> {
        let entry = self.shared_entry_id(game)?;
        let local = matches!(scope, Scope::Local);
        if let Some(version) = version {
            let changed = self.0.execute(
                "INSERT INTO cheat_defaults(entry_id, local, version_id)
                 SELECT r.entry_id, ?2, v.id FROM cheat_versions v
                 JOIN cheat_resources r ON r.id = v.resource_id
                 WHERE r.entry_id = ?1 AND v.id = ?3
                 ON CONFLICT(entry_id, local) DO UPDATE SET version_id = excluded.version_id",
                params![entry, local, version],
            )?;
            ensure!(changed == 1, "所选版本未关联此游戏");
        } else {
            self.0.execute(
                "DELETE FROM cheat_defaults WHERE entry_id = ?1 AND local = ?2",
                params![entry, local],
            )?;
        }
        Ok(())
    }

    /// Defaults naming a deleted resource are passed over, so a local override falls back to
    /// the shared default. A duplicate version resolves to the one `cheat_versions` lists.
    pub fn cheat_defaults(&self, game: i64) -> Result<Defaults> {
        let mut query = self.0.prepare(
            "SELECT d.local, (SELECT c.id FROM cheat_versions c
                 WHERE c.resource_id = v.resource_id AND c.data = v.data
                 ORDER BY c.sequence, c.id LIMIT 1)
             FROM cheat_defaults d
             JOIN cheat_versions v ON v.id = d.version_id
             JOIN cheat_resources r ON r.id = v.resource_id
             WHERE d.entry_id = ?1 AND r.deleted = 0",
        )?;
        let mut rows = query.query([self.shared_entry_id(game)?])?;
        let mut defaults = Defaults::default();
        while let Some(row) = rows.next()? {
            if row.get::<_, bool>(0)? {
                defaults.local = Some(row.get(1)?);
            } else {
                defaults.shared = Some(row.get(1)?);
            }
        }
        Ok(defaults)
    }

    pub fn create_cheat(&mut self, metadata: &Metadata, game: Option<i64>) -> Result<String> {
        ensure!(!metadata.name.trim().is_empty(), "请填写资源名称");
        let tx = self.0.transaction()?;
        let entry = Self::cheat_entry(&tx, game)?;
        let id = tx.query_row(
            "INSERT INTO cheat_resources(entry_id, metadata) VALUES (?1, ?2) RETURNING id",
            params![entry, serde_json::to_string(metadata)?],
            |row| row.get(0),
        )?;
        tx.commit()?;
        Ok(id)
    }

    pub fn update_cheat_source(&mut self, resource: &str, url: &str) -> Result<()> {
        super::packages::validate_link(url)?;
        ensure!(
            self.0.execute(
                "UPDATE cheat_resources SET metadata = json_set(metadata, '$.source_url', ?2)
                 WHERE id = ?1",
                params![resource, url],
            )? == 1,
            "找不到资源"
        );
        Ok(())
    }

    pub fn cheat_resources(&self) -> Result<Vec<Resource>> {
        let mut query = self
            .0
            .prepare("SELECT id, entry_id, metadata FROM cheat_resources WHERE deleted = 0 ORDER BY rowid")?;
        let mut rows = query.query([])?;
        let mut resources = Vec::new();
        while let Some(row) = rows.next()? {
            resources.push(Resource {
                id: row.get(0)?,
                entry_id: row.get(1)?,
                metadata: serde_json::from_str(row.get_ref(2)?.as_str()?)?,
            });
        }
        Ok(resources)
    }

    pub fn append_cheat_version(
        &mut self,
        resource: &str,
        kind: Kind,
        data: &VersionData,
    ) -> Result<String> {
        ensure!(
            !data.personal || data.parent_id.is_some(),
            "个人修改需要父版本"
        );
        let tx = self.0.transaction()?;
        let version = Self::insert_version(&tx, resource, kind, data)?;
        tx.commit()?;
        Ok(version)
    }

    pub(super) fn insert_version(
        tx: &Connection,
        resource: &str,
        kind: Kind,
        data: &VersionData,
    ) -> Result<String> {
        let raw: String = tx.query_row(
            "SELECT metadata FROM cheat_resources WHERE id = ?1",
            [resource],
            |row| row.get(0),
        )?;
        let mut metadata: Metadata = serde_json::from_str(&raw)?;
        if metadata.kind != kind {
            ensure!(metadata.kind == Kind::Link, "版本类型与资源不符");
            metadata.kind = kind;
            tx.execute(
                "UPDATE cheat_resources SET metadata = ?2 WHERE id = ?1",
                params![resource, serde_json::to_string(&metadata)?],
            )?;
        }
        let version = tx.query_row(
            "INSERT INTO cheat_versions(resource_id, data) VALUES (?1, ?2) RETURNING id",
            params![resource, serde_json::to_string(data)?],
            |row| row.get(0),
        )?;
        Ok(version)
    }

    /// History in shared creation order. Edited notes replace the collected instructions and
    /// features. Identical versions made on two devices are listed once, as the earliest.
    pub fn cheat_versions(&self, resource: &str) -> Result<Vec<Version>> {
        let mut query = self.0.prepare(
            "SELECT v.id, v.data, n.instructions, n.features FROM cheat_versions v
             LEFT JOIN cheat_notes n ON n.version_id = v.id
             WHERE v.resource_id = ?1 AND NOT EXISTS (
                SELECT 1 FROM cheat_versions d WHERE d.resource_id = v.resource_id
                AND d.data = v.data AND (d.sequence, d.id) < (v.sequence, v.id))
             ORDER BY v.sequence, v.id",
        )?;
        let mut rows = query.query([resource])?;
        let mut versions = Vec::new();
        while let Some(row) = rows.next()? {
            let mut data: VersionData = serde_json::from_str(row.get_ref(1)?.as_str()?)?;
            if let Some(instructions) = row.get::<_, Option<String>>(2)? {
                data.instructions = instructions;
                data.features = serde_json::from_str(row.get_ref(3)?.as_str()?)?;
            }
            versions.push(Version {
                id: row.get(0)?,
                data,
            });
        }
        Ok(versions)
    }
}
