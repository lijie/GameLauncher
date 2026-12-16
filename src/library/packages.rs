//! Inert, in-memory snapshots. Only a validated snapshot can enter the catalog.
use super::{Library, catalog::*};
use anyhow::{Context, Result, ensure};
use rusqlite::{OptionalExtension, TransactionBehavior, params};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, fs, io::Write, path::Path};

mod copies;
mod input;
pub mod migration;
pub use copies::{CopyReview, RuntimeCopy};
use input::{LIMIT, check_files, read_disk};

pub struct Package {
    metadata: Metadata,
    data: VersionData,
    objects: BTreeMap<String, Vec<u8>>,
    game_id: Option<i64>,
    resource_id: Option<String>,
}

impl Package {
    pub fn metadata(&self) -> &Metadata {
        &self.metadata
    }
    pub fn version(&self) -> &VersionData {
        &self.data
    }
}

pub(super) fn digest(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct GameHint {
    name: String,
    version: String,
    channel: String,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Manifest {
    schema_version: u32,
    name: String,
    #[serde(rename = "type")]
    kind: Kind,
    files: Vec<String>,
    entry: Option<String>,
    #[serde(default)]
    original_name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    game_id: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    resource_id: Option<String>,
    #[serde(default)]
    author: String,
    #[serde(default)]
    author_url: String,
    #[serde(default)]
    source_url: String,
    #[serde(default, skip_serializing_if = "SourceStatus::is_unknown")]
    source_status: SourceStatus,
    #[serde(default)]
    notes: String,
    #[serde(default)]
    tags: Vec<String>,
    #[serde(default)]
    instructions: String,
    #[serde(default)]
    evidence: String,
    #[serde(default)]
    features: Vec<Feature>,
    #[serde(default)]
    entries: Vec<TextEntry>,
    #[serde(default)]
    resource_version: String,
    #[serde(default)]
    game: GameHint,
    #[serde(default)]
    compatibility: Option<String>,
}

const MANIFEST_LIMIT: usize = 4 * 1024 * 1024;

/// The manifest names a schema version this build does not read. Nothing was imported.
#[derive(Debug)]
pub struct UnsupportedSchema(pub serde_json::Value);

impl std::fmt::Display for UnsupportedSchema {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "不支持的清单版本 {}，仅支持 1", self.0)
    }
}

impl std::error::Error for UnsupportedSchema {}

/// Checks the version before the fields, so a newer manifest is reported as such.
fn parse_manifest(raw: &[u8]) -> Result<Manifest> {
    ensure!(raw.len() <= MANIFEST_LIMIT, "清单超限");
    let value: serde_json::Value = serde_json::from_slice(raw)?;
    // A missing version is an invalid manifest, reported by the field check below.
    if let Some(version) = value.get("schemaVersion").filter(|v| **v != 1) {
        return Err(UnsupportedSchema(version.clone()).into());
    }
    Ok(serde_json::from_value(value)?)
}

fn entry_kind(path: &str) -> Option<Kind> {
    match path.rsplit_once('.')?.1.to_ascii_lowercase().as_str() {
        "exe" => Some(Kind::Trainer),
        "ct" => Some(Kind::Ct),
        _ => None,
    }
}

impl Manifest {
    fn portable_bytes(&self) -> Result<Vec<u8>> {
        let bytes = serde_json::to_vec_pretty(self)?;
        ensure!(bytes.len() <= MANIFEST_LIMIT, "清单超限");
        Ok(bytes)
    }

    fn validate(&self) -> Result<()> {
        check_files(self.files.iter().map(String::as_str))?;
        ensure!(
            !self.files.iter().any(|p| input::private_path(p)),
            "请移除日志、缓存或本机设置"
        );
        match self.kind {
            Kind::Ct | Kind::Trainer => {
                let entry = self.entry.as_ref().context("缺少入口")?;

                ensure!(
                    self.files.contains(entry)
                        && entry_kind(entry) == Some(self.kind)
                        && self.entries.is_empty(),
                    "入口与类型或文件清单不符"
                );
            }
            Kind::Text => ensure!(
                self.entry.is_none()
                    && !self.entries.is_empty()
                    && self.entries.iter().all(|e| !e.content.trim().is_empty()),
                "缺少文本秘籍或包含入口"
            ),
            Kind::Link => ensure!(
                self.entry.is_none()
                    && self.files.is_empty()
                    && self.entries.is_empty()
                    && web_url(&self.source_url),
                "仅链接需要来源且不能包含文件"
            ),
        }
        Ok(())
    }
}

/// Raised when a raw input has several possible entries. Nothing was imported.
#[derive(Debug)]
pub struct EntryRequired {
    pub candidates: Vec<String>,
    pub files: Vec<String>,
}

impl std::fmt::Display for EntryRequired {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "请选择入口（{} 个候选）", self.candidates.len())
    }
}

impl std::error::Error for EntryRequired {}

fn web_url(url: &str) -> bool {
    ["https://", "http://"].iter().any(|s| {
        url.strip_prefix(s)
            .is_some_and(|u| !u.is_empty() && !u.contains(char::is_whitespace))
    })
}

fn infer(name: &str, mut files: Vec<String>, entry: Option<&str>) -> Result<Manifest> {
    files.sort();
    let candidates: Vec<String> = files
        .iter()
        .filter(|p| entry_kind(p).is_some())
        .cloned()
        .collect();
    let chosen = if let Some(entry) = entry {
        ensure!(
            candidates.iter().any(|c| c == entry),
            "所选入口不在候选列表中"
        );
        Some(entry.to_owned())
    } else if candidates.len() > 1 {
        return Err(EntryRequired { candidates, files }.into());
    } else {
        candidates.into_iter().next()
    };
    let kind = match chosen.as_deref() {
        Some(p) => entry_kind(p).context("不支持的入口")?,
        None if files.len() == 1 && files[0].to_lowercase().ends_with(".txt") => Kind::Text,
        _ => anyhow::bail!("缺少入口"),
    };
    Ok(Manifest {
        schema_version: 1,
        name: name.into(),
        original_name: name.into(),
        files,
        kind,
        entry: chosen,
        ..Default::default()
    })
}

pub fn validate_link(url: &str) -> Result<Package> {
    build(
        Manifest {
            schema_version: 1,
            name: url.into(),
            source_url: url.into(),
            ..Default::default()
        },
        None,
        BTreeMap::new(),
    )
}

pub fn validate_package(path: &Path, entry: Option<&str>) -> Result<Package> {
    let path = std::path::absolute(path)?;
    input::check_disk(&path)?;
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .context("无效文件名")?;
    let directory = path.is_dir();
    if !directory && name.to_lowercase().ends_with(".url") {
        return internet_shortcut(&path, name);
    }
    if !directory && name.to_lowercase().ends_with(".zip") {
        let mut contents = input::archive(&path)?;
        let readme = contents
            .remove("README.md")
            .map(String::from_utf8)
            .transpose()?;
        if let Some(raw) = contents.remove("manifest.json") {
            let m = parse_manifest(&raw)?;
            ensure!(m.files.len() == contents.len(), "压缩包与清单不符");
            return build(m, readme, contents);
        }
        contents.retain(|path, _| !input::private_path(path));
        let m = infer(name, contents.keys().cloned().collect(), entry)?;
        return inferred_text(m, readme, contents);
    }
    let root = if directory {
        path.as_path()
    } else {
        path.parent().context("缺少资源目录")?
    };
    let manifest = root.join("manifest.json");
    let explicit = if directory {
        manifest.try_exists()?
    } else {
        name.eq_ignore_ascii_case("manifest.json")
    };
    let m = if explicit {
        parse_manifest(&read_disk(&manifest, &mut (MANIFEST_LIMIT as u64))?)?
    } else if directory {
        infer(name, input::list(root)?, entry)?
    } else {
        infer(name, vec![name.into()], entry)?
    };
    let mut remaining = LIMIT;
    let readme_path = root.join("README.md");
    let readme = if (explicit || directory) && readme_path.try_exists()? {
        Some(String::from_utf8(read_disk(&readme_path, &mut remaining)?)?)
    } else {
        None
    };
    check_files(m.files.iter().map(String::as_str))?;
    let mut contents = BTreeMap::new();
    for file in &m.files {
        contents.insert(file.clone(), read_disk(&root.join(file), &mut remaining)?);
    }
    if explicit {
        build(m, readme, contents)
    } else {
        inferred_text(m, readme, contents)
    }
}

/// Reads only the URL line of a Windows Internet Shortcut; never opens it.
fn internet_shortcut(path: &Path, name: &str) -> Result<Package> {
    let raw = read_disk(path, &mut (64 * 1024))?;
    let text = String::from_utf8_lossy(&raw);
    let url = text
        .lines()
        .find_map(|l| l.trim().strip_prefix("URL="))
        .context("快捷方式缺少 URL")?
        .trim();
    ensure!(web_url(url), "快捷方式仅支持 HTTP 或 HTTPS 链接");
    let mut package = validate_link(url)?;
    package.metadata.name = name[..name.len() - 4].into();
    package.metadata.original_name = name.into();
    Ok(package)
}

/// A new text resource typed or pasted in the editor.
pub fn validate_text(name: &str, entries: Vec<TextEntry>) -> Result<Package> {
    build(
        Manifest {
            schema_version: 1,
            name: name.trim().into(),
            kind: Kind::Text,
            entries,
            ..Default::default()
        },
        None,
        BTreeMap::new(),
    )
}

/// Editable preview fields. Content and entry stay fixed.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Revision {
    pub name: String,
    pub author: String,
    pub author_url: String,
    pub source_url: String,
    pub notes: String,
    pub tags: Vec<String>,
    pub release: String,
    pub game_name: String,
    pub game_version: String,
    pub channel: String,
    pub instructions: String,
    pub entries: Vec<TextEntry>,
}

impl From<&Package> for Revision {
    fn from(p: &Package) -> Self {
        let (m, d) = (&p.metadata, &p.data);
        Self {
            name: m.name.clone(),
            author: m.author.clone(),
            author_url: m.author_url.clone(),
            source_url: m.source_url.clone(),
            notes: m.notes.clone(),
            tags: m.tags.clone(),
            release: d.release.clone(),
            game_name: d.game_name.clone(),
            game_version: d.game_version.clone(),
            channel: d.channel.clone(),
            instructions: d.instructions.clone(),
            entries: d.text_entries.clone(),
        }
    }
}

impl Package {
    /// Identifies the reviewed content: kind, entry, file tree and text.
    pub fn fingerprint(&self) -> String {
        let files: Vec<_> = self
            .data
            .files
            .iter()
            .map(|f| (&f.path, &f.object_id))
            .collect();
        let framed = serde_json::to_vec(&(
            self.metadata.kind,
            &self.data.entry_path,
            files,
            &self.data.text_entries,
            &self.data.readme,
            &self.data.features,
            &self.data.evidence,
        ))
        .expect("serialize fingerprint");
        format!("preview-v1:{}", digest(&framed))
    }

    pub fn file_sizes(&self) -> Vec<(&str, usize)> {
        self.data
            .files
            .iter()
            .map(|f| (f.path.as_str(), self.objects[&f.object_id].len()))
            .collect()
    }

    pub fn target(&self) -> (Option<i64>, Option<&str>) {
        (self.game_id, self.resource_id.as_deref())
    }

    /// Choose the game and, optionally, an existing resource to append to.
    pub fn retarget(&mut self, game: Option<i64>, resource: Option<String>) {
        self.game_id = game;
        self.resource_id = resource;
    }

    /// Applies edits atomically: on error the package is unchanged.
    pub fn revise(&mut self, r: Revision) -> Result<()> {
        let mut m = manifest(self.metadata.clone(), self.data.clone());
        m.name = r.name.trim().into();
        m.author = r.author.trim().into();
        m.author_url = r.author_url.trim().into();
        m.source_url = r.source_url.trim().into();
        m.notes = r.notes;
        m.tags = r.tags;
        m.resource_version = r.release.trim().into();
        m.game = GameHint {
            name: r.game_name.trim().into(),
            version: r.game_version.trim().into(),
            channel: r.channel.trim().into(),
        };
        m.instructions = r.instructions;
        if self.metadata.kind == Kind::Text {
            m.entries = r.entries;
        }
        let contents = self
            .data
            .files
            .iter()
            .map(|f| (f.path.clone(), self.objects[&f.object_id].clone()))
            .collect();
        // Only edits are held to web links; stored and Agent manifests keep the v1 contract.
        for url in [&m.source_url, &m.author_url] {
            ensure!(
                url.is_empty() || web_url(url),
                "链接须以 http:// 或 https:// 开头"
            );
        }
        let mut revised = build(m, self.data.readme.clone(), contents)?;
        revised.game_id = self.game_id;
        revised.resource_id = self.resource_id.take();
        *self = revised;
        Ok(())
    }
}

fn manifest(metadata: Metadata, data: VersionData) -> Manifest {
    Manifest {
        schema_version: 1,
        name: metadata.name,
        kind: metadata.kind,
        original_name: metadata.original_name,
        files: data.files.into_iter().map(|file| file.path).collect(),
        entry: data.entry_path,
        author: metadata.author,
        author_url: metadata.author_url,
        source_url: metadata.source_url,
        source_status: metadata.source_status,
        notes: metadata.notes,
        tags: metadata.tags,
        game: GameHint {
            name: data.game_name,
            version: data.game_version,
            channel: data.channel,
        },
        resource_version: data.release,
        instructions: data.instructions,
        evidence: data.evidence,
        features: data.features,
        entries: data.text_entries,
        compatibility: Some("unverified".into()),
        game_id: None,
        resource_id: None,
    }
}

fn inferred_text(
    mut m: Manifest,
    readme: Option<String>,
    contents: BTreeMap<String, Vec<u8>>,
) -> Result<Package> {
    if m.kind == Kind::Text {
        ensure!(contents[&m.files[0]].len() < MANIFEST_LIMIT, "文本超限");
        m.entries.push(TextEntry {
            category: String::new(),
            name: m.name.clone(),
            content: std::str::from_utf8(&contents[&m.files[0]])
                .context("文本不是 UTF-8 编码，请另存为 UTF-8 后重试")?
                .into(),
            usage: String::new(),
        });
    }
    build(m, readme, contents)
}

fn build(
    mut m: Manifest,
    readme: Option<String>,
    mut contents: BTreeMap<String, Vec<u8>>,
) -> Result<Package> {
    ensure!(
        m.schema_version == 1 && !m.name.trim().is_empty(),
        "无效清单版本或名称"
    );
    ensure!(
        m.compatibility.as_deref().is_none_or(|v| v == "unverified"),
        "不接受包内验证"
    );
    m.validate()?;
    if m.original_name.is_empty() {
        m.original_name = m.entry.clone().unwrap_or_default();
    }
    m.compatibility = Some("unverified".into());
    m.portable_bytes()?;
    let mut objects = BTreeMap::new();
    let mut files = vec![];
    for file in m.files {
        let bytes = contents.remove(&file).context("缺少清单文件")?;
        let object_id = digest(&bytes);
        files.push(FileRef {
            path: file,
            object_id: object_id.clone(),
        });
        objects.insert(object_id, bytes);
    }
    let mut package = Package {
        metadata: Metadata {
            name: m.name,
            kind: m.kind,
            original_name: m.original_name,
            author: m.author,
            author_url: m.author_url,
            source_url: m.source_url,
            source_status: m.source_status,
            notes: m.notes,
            tags: m.tags,
        },
        data: VersionData {
            files,
            entry_path: m.entry,
            readme,
            game_name: m.game.name,
            channel: m.game.channel,
            game_version: m.game.version,
            release: m.resource_version,
            instructions: m.instructions,
            evidence: m.evidence,
            features: m.features,
            text_entries: m.entries,
            ..Default::default()
        },
        objects,
        game_id: m.game_id,
        resource_id: m.resource_id,
    };
    // Appending must not replace the resource's author or rename earlier releases.
    if package.metadata.kind != Kind::Link || package.data != VersionData::default() {
        // The snapshot describes the release; whether its link still works changes later.
        package.data.imported_metadata = Some(Metadata {
            source_status: SourceStatus::Unknown,
            ..package.metadata.clone()
        });
    }
    Ok(package)
}

impl Metadata {
    fn fill_missing(&mut self, fallback: &Self) {
        for (field, value) in [
            (&mut self.source_url, &fallback.source_url),
            (&mut self.author, &fallback.author),
            (&mut self.author_url, &fallback.author_url),
            (&mut self.notes, &fallback.notes),
        ] {
            if field.is_empty() {
                field.clone_from(value);
            }
        }
        for tag in &fallback.tags {
            if !self.tags.contains(tag) {
                self.tags.push(tag.clone());
            }
        }
    }
}

/// The result of importing one package.
#[derive(Debug, Clone, PartialEq)]
pub struct Imported {
    pub resource_id: String,
    /// The version holding the package's content. None for a source link alone.
    pub version_id: Option<String>,
    pub created_resource: bool,
    /// A version was appended. Defaults are unchanged, so on an existing resource it is a
    /// candidate.
    pub added_version: bool,
}

/// The result of refreshing a resource from a manifest.
#[derive(Debug, Default, PartialEq)]
pub struct Updated {
    pub version_id: Option<String>,
    pub added_version: bool,
    /// What changed: `metadata`, `notes` or `version`.
    pub changes: Vec<&'static str>,
    /// Version fields the manifest gave differently for unchanged content. A collected
    /// version is never rewritten, so these were left as they are.
    pub ignored: Vec<&'static str>,
}

/// An existing resource the player should see before importing again.
#[derive(Debug, Serialize)]
pub struct Duplicate {
    pub resource_id: String,
    pub entry_id: Option<String>,
    pub name: String,
    pub version_id: Option<String>,
    pub identical: bool,
    pub shared_files: usize,
    pub same_source: bool,
}

fn store_objects(
    tx: &rusqlite::Transaction<'_>,
    files: &[FileRef],
    objects: &BTreeMap<String, Vec<u8>>,
) -> Result<()> {
    let mut insert =
        tx.prepare("INSERT INTO cheat_objects(id,bytes) VALUES(?1,?2) ON CONFLICT(id) DO NOTHING")?;
    let mut seen = std::collections::BTreeSet::new();
    for file in files {
        if seen.insert(&file.object_id) {
            insert.execute(params![file.object_id, objects[&file.object_id]])?;
        }
    }
    Ok(())
}

impl Library {
    /// Existing resources sharing content or source with an unimported package.
    pub fn package_duplicates(&self, package: &Package) -> Result<Vec<Duplicate>> {
        let objects: std::collections::BTreeSet<_> =
            package.data.files.iter().map(|f| &f.object_id).collect();
        let mut found = vec![];
        for resource in self.cheat_resources()? {
            let same_source = !package.metadata.source_url.is_empty()
                && resource.metadata.source_url == package.metadata.source_url;
            let duplicate = |version_id, identical, shared_files| Duplicate {
                resource_id: resource.id.clone(),
                entry_id: resource.entry_id.clone(),
                name: resource.metadata.name.clone(),
                version_id,
                identical,
                shared_files,
                same_source,
            };
            let mut best: Option<Duplicate> = None;
            for version in self.cheat_versions(&resource.id)? {
                let d = &version.data;
                let shared_files = d
                    .files
                    .iter()
                    .filter(|f| objects.contains(&f.object_id))
                    .count();
                let identical = (!d.files.is_empty() || !d.text_entries.is_empty())
                    && d.files == package.data.files
                    && d.entry_path == package.data.entry_path
                    && d.text_entries == package.data.text_entries;
                if (shared_files > 0 || identical)
                    && best
                        .as_ref()
                        .is_none_or(|b| (identical, shared_files) > (b.identical, b.shared_files))
                {
                    best = Some(duplicate(Some(version.id), identical, shared_files));
                }
            }
            if let Some(found_here) =
                best.or_else(|| same_source.then(|| duplicate(None, false, 0)))
            {
                found.push(found_here);
            }
        }
        Ok(found)
    }

    /// Saves edited text as a personal version and keeps the parent unchanged.
    pub fn edit_text_version(
        &mut self,
        resource: &str,
        parent: &str,
        entries: &[TextEntry],
    ) -> Result<String> {
        let base = self
            .cheat_versions(resource)?
            .into_iter()
            .find(|v| v.id == parent)
            .context("找不到版本")?;
        if base.data.text_entries == entries {
            return Ok(base.id);
        }
        let metadata = self
            .cheat_resources()?
            .into_iter()
            .find(|r| r.id == resource)
            .context("找不到资源")?
            .metadata;
        ensure!(metadata.kind == Kind::Text, "仅文本秘籍可直接编辑");
        let mut data = base.data;
        data.text_entries = entries.to_vec();
        data.personal = true;
        data.parent_id = Some(base.id);
        let m = manifest(metadata, data.clone());
        m.validate()?;
        m.portable_bytes()?;
        self.append_cheat_version(resource, Kind::Text, &data)
    }

    pub fn import_package(&mut self, package: &Package) -> Result<String> {
        Ok(self.import_cheat(package)?.resource_id)
    }

    /// Imports a package, reporting whether a resource or version was added. Importing the
    /// same package again changes nothing.
    pub fn import_cheat(&mut self, package: &Package) -> Result<Imported> {
        let tx = self
            .0
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let imported = Self::import_in(&tx, package)?;
        tx.commit()?;
        Ok(imported)
    }

    /// What `import_package` would do. The work is rolled back, so the library is unchanged.
    pub fn check_import(&mut self, package: &Package) -> Result<Imported> {
        let tx = self.0.transaction()?;
        Self::import_in(&tx, package)
        // Dropping the transaction rolls it back.
    }

    fn import_in(tx: &rusqlite::Transaction<'_>, package: &Package) -> Result<Imported> {
        let entry = Self::cheat_entry(tx, package.game_id)?;
        let metadata = serde_json::to_string(&package.metadata)?;
        let mut version = std::borrow::Cow::Borrowed(&package.data);
        let source_only =
            package.metadata.kind == Kind::Link && package.data == VersionData::default();
        let mut created = false;
        let id = if let Some(id) = &package.resource_id {
            let (current, raw): (Option<String>, String) = tx
                .query_row(
                    "SELECT entry_id,metadata FROM cheat_resources WHERE id=?1 AND deleted=0",
                    [id],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional()?
                .context("找不到资源")?;
            ensure!(entry.is_none() || entry == current, "资源与游戏不匹配");
            let old: Metadata = serde_json::from_str(&raw)?;
            ensure!(
                old.kind == package.metadata.kind || old.kind == Kind::Link,
                "资源类型不符"
            );
            if version.imported_metadata.is_some() {
                version
                    .to_mut()
                    .imported_metadata
                    .as_mut()
                    .unwrap()
                    .fill_missing(&old);
            }
            if old.kind == Kind::Link && package.metadata.kind != Kind::Link {
                let mut merged = old;
                merged.kind = package.metadata.kind;
                merged.original_name = package.metadata.original_name.clone();
                merged.fill_missing(&package.metadata);
                if merged.source_status.is_unknown() {
                    merged.source_status = package.metadata.source_status;
                }
                tx.execute(
                    "UPDATE cheat_resources SET metadata=?2 WHERE id=?1",
                    params![id, serde_json::to_string(&merged)?],
                )?;
            }
            id.clone()
        } else {
            // Version snapshots include the original metadata, even for explicit appends.
            let data = serde_json::to_string(version.as_ref())?;
            let existing: Option<(String, Option<String>)> = tx.query_row(
                "SELECT r.id, v.id FROM cheat_resources r LEFT JOIN cheat_versions v ON r.id=v.resource_id
                 WHERE r.entry_id IS ?1 AND r.deleted=0 AND (v.data=?3 OR (v.id IS NULL AND ?4
                    AND json_remove(r.metadata,'$.source_status')=json_remove(?2,'$.source_status')))
                 ORDER BY v.sequence, v.id LIMIT 1",
                params![entry,metadata,data,source_only], |r| Ok((r.get(0)?, r.get(1)?))).optional()?;
            if let Some((resource_id, version_id)) = existing {
                return Ok(Imported {
                    resource_id,
                    version_id,
                    created_resource: false,
                    added_version: false,
                });
            }
            created = true;
            tx.query_row(
                "INSERT INTO cheat_resources(entry_id,metadata) VALUES(?1,?2) RETURNING id",
                params![entry, metadata],
                |r| r.get(0),
            )?
        };
        let mut imported = Imported {
            resource_id: id,
            version_id: None,
            created_resource: created,
            added_version: false,
        };
        if source_only {
            return Ok(imported);
        }
        store_objects(tx, &version.files, &package.objects)?;
        let data = serde_json::to_string(version.as_ref())?;
        imported.version_id = tx
            .query_row(
                "SELECT id FROM cheat_versions WHERE resource_id=?1 AND data=?2
                 ORDER BY sequence, id LIMIT 1",
                params![imported.resource_id, data],
                |r| r.get(0),
            )
            .optional()?;
        if imported.version_id.is_none() {
            imported.version_id = Some(Self::insert_version(
                tx,
                &imported.resource_id,
                package.metadata.kind,
                &version,
            )?);
            imported.added_version = true;
        }
        Ok(imported)
    }

    /// Refreshes a resource from an Agent manifest. Author, links, source status and tags are
    /// taken when given. The same content updates the version notes; new content is appended
    /// as a candidate version. Originals, defaults and local trust are never changed.
    pub fn update_cheat(&mut self, resource: &str, package: &Package) -> Result<Updated> {
        ensure!(
            package.resource_id.as_deref().is_none_or(|id| id == resource),
            "清单中的资源与目标不符"
        );
        let tx = self
            .0
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let (entry, raw): (Option<String>, String) = tx
            .query_row(
                "SELECT entry_id, metadata FROM cheat_resources WHERE id=?1 AND deleted=0",
                [resource],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?
            .context("找不到资源")?;
        ensure!(
            package.game_id.is_none() || Self::cheat_entry(&tx, package.game_id)? == entry,
            "资源与游戏不匹配"
        );
        let old: Metadata = serde_json::from_str(&raw)?;
        let new = &package.metadata;
        let source_only = new.kind == Kind::Link && package.data == VersionData::default();
        ensure!(
            source_only || new.kind == old.kind || old.kind == Kind::Link,
            "资源类型不符"
        );
        let mut updated = Updated::default();
        let mut metadata = old.clone();
        for (field, value) in [
            (&mut metadata.author, &new.author),
            (&mut metadata.author_url, &new.author_url),
            (&mut metadata.source_url, &new.source_url),
        ] {
            if !value.is_empty() {
                field.clone_from(value);
            }
        }
        if !new.source_status.is_unknown() {
            metadata.source_status = new.source_status;
        }
        for tag in &new.tags {
            if !metadata.tags.contains(tag) {
                metadata.tags.push(tag.clone());
            }
        }
        if metadata != old {
            tx.execute(
                "UPDATE cheat_resources SET metadata=?2 WHERE id=?1",
                params![resource, serde_json::to_string(&metadata)?],
            )?;
            updated.changes.push("metadata");
        }
        if source_only {
            tx.commit()?;
            return Ok(updated);
        }
        let d = &package.data;
        let same = Self::versions_in(&tx, resource)?.into_iter().find(|(_, raw, _)| {
            raw.files == d.files && raw.entry_path == d.entry_path && raw.text_entries == d.text_entries
        });
        match same {
            // Same content: only the notes can change, and only for the features it already has.
            // A value replaces the current note only where it differs from what was collected,
            // so resending the original manifest keeps the player's edits.
            Some((id, raw, v)) => {
                ensure!(
                    d.features.is_empty() || d.features.len() == raw.features.len(),
                    "内容相同但功能数量不同，请保持与已收藏版本一致的功能列表"
                );
                for (name, theirs, ours) in [
                    ("release", &d.release, &raw.release),
                    ("gameVersion", &d.game_version, &raw.game_version),
                    ("channel", &d.channel, &raw.channel),
                    ("evidence", &d.evidence, &raw.evidence),
                ] {
                    if !theirs.is_empty() && theirs != ours {
                        updated.ignored.push(name);
                    }
                }
                if d.readme.is_some() && d.readme != raw.readme {
                    updated.ignored.push("readme");
                }
                let changed = |theirs: &String, collected: &String, current: &String| {
                    if theirs.is_empty() || theirs == collected {
                        current.clone()
                    } else {
                        theirs.clone()
                    }
                };
                let instructions = changed(&d.instructions, &raw.instructions, &v.instructions);
                let mut features = v.features.clone();
                for ((feature, collected), theirs) in
                    features.iter_mut().zip(&raw.features).zip(&d.features)
                {
                    for (field, original, new) in [
                        (&mut feature.original, &collected.original, &theirs.original),
                        (&mut feature.zh, &collected.zh, &theirs.zh),
                        (&mut feature.hotkey, &collected.hotkey, &theirs.hotkey),
                        (&mut feature.note, &collected.note, &theirs.note),
                        (&mut feature.source, &collected.source, &theirs.source),
                    ] {
                        *field = changed(new, original, field);
                    }
                }
                if instructions != v.instructions || features != v.features {
                    tx.execute(
                        "INSERT INTO cheat_notes VALUES (?1, ?2, ?3)
                         ON CONFLICT(version_id) DO UPDATE SET
                             instructions = excluded.instructions, features = excluded.features",
                        params![id, instructions, serde_json::to_string(&features)?],
                    )?;
                    updated.changes.push("notes");
                }
                updated.version_id = Some(id);
            }
            _ => {
                let mut append = Package {
                    metadata: package.metadata.clone(),
                    data: package.data.clone(),
                    objects: package.objects.clone(),
                    game_id: None,
                    resource_id: Some(resource.into()),
                };
                append.metadata.source_status = metadata.source_status;
                let imported = Self::import_in(&tx, &append)?;
                if imported.added_version {
                    updated.changes.push("version");
                    updated.added_version = true;
                }
                updated.version_id = imported.version_id;
            }
        }
        tx.commit()?;
        Ok(updated)
    }

    /// Every version of a resource in history order: as collected, and with edited notes applied.
    fn versions_in(
        tx: &rusqlite::Transaction<'_>,
        resource: &str,
    ) -> Result<Vec<(String, VersionData, VersionData)>> {
        let mut query = tx.prepare(
            "SELECT v.id, v.data, n.instructions, n.features FROM cheat_versions v
             LEFT JOIN cheat_notes n ON n.version_id = v.id
             WHERE v.resource_id = ?1 ORDER BY v.sequence, v.id",
        )?;
        let mut rows = query.query([resource])?;
        let mut versions = Vec::new();
        while let Some(row) = rows.next()? {
            let raw: VersionData = serde_json::from_str(row.get_ref(1)?.as_str()?)?;
            let mut data = raw.clone();
            if let Some(instructions) = row.get::<_, Option<String>>(2)? {
                data.instructions = instructions;
                data.features = serde_json::from_str(row.get_ref(3)?.as_str()?)?;
            }
            versions.push((row.get(0)?, raw, data));
        }
        Ok(versions)
    }

    fn read_original(&self, file: &FileRef) -> Result<Vec<u8>> {
        let bytes: Vec<u8> = self
            .0
            .query_row(
                "SELECT bytes FROM cheat_objects WHERE id=?1",
                [&file.object_id],
                |r| r.get(0),
            )
            .context("原件尚未同步完成、缺失或无法读取")?;
        ensure!(digest(&bytes) == file.object_id, "原件损坏");
        Ok(bytes)
    }

    fn write_originals(&self, files: &[FileRef], root: &Path) -> Result<()> {
        check_files(files.iter().map(|f| f.path.as_str()))?;
        for file in files {
            let bytes = self.read_original(file)?;
            let path = root.join(&file.path);
            fs::create_dir_all(path.parent().unwrap())?;
            fs::File::create_new(path)?.write_all(&bytes)?;
        }
        Ok(())
    }

    pub fn export_package(&self, resource: &str, version: Option<&str>, out: &Path) -> Result<()> {
        let metadata = self
            .cheat_resources()?
            .into_iter()
            .find(|r| r.id == resource)
            .context("找不到资源")?
            .metadata;
        let data = match version {
            Some(version) => {
                self.cheat_versions(resource)?
                    .into_iter()
                    .find(|v| v.id == version)
                    .context("找不到版本")?
                    .data
            }
            None if metadata.kind == Kind::Link => self
                .cheat_versions(resource)?
                .pop()
                .map(|v| v.data)
                .unwrap_or_default(),
            None => anyhow::bail!("请选择资源版本"),
        };
        ensure!(!out.try_exists()?, "导出目标已存在");
        let stage = tempfile::tempdir_in(out.parent().context("缺少目标目录")?)?;
        self.write_package(metadata, data, stage.path())?;
        fs::rename(stage.path(), out)?;
        Ok(())
    }

    /// Write one version as a v1 package into the empty folder `root`: its originals, its
    /// README and a manifest in the release's own metadata.
    fn write_package(&self, metadata: Metadata, data: VersionData, root: &Path) -> Result<()> {
        let metadata = data.imported_metadata.clone().unwrap_or(metadata);
        self.write_originals(&data.files, root)?;
        let readme = data.readme.clone();
        let m = manifest(metadata, data);
        if let Some(readme) = readme {
            fs::File::create_new(root.join("README.md"))?.write_all(readme.as_bytes())?;
        }
        m.validate()?;
        fs::File::create_new(root.join("manifest.json"))?.write_all(&m.portable_bytes()?)?;
        Ok(())
    }
}

/// Check a version manifest received from another device before it enters the catalog.
pub(super) fn validate_synced_version(kind: Kind, data: &VersionData) -> Result<()> {
    check_files(data.files.iter().map(|f| f.path.as_str()))?;
    ensure!(
        data.files.iter().all(|f| f.object_id.len() == 64
            && f.object_id.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))),
        "无效原件标识"
    );
    ensure!(
        data.imported_metadata.as_ref().is_none_or(|m| m.kind == kind),
        "版本与资源类型不符"
    );
    ensure!(!data.personal || data.parent_id.is_some(), "个人修改需要父版本");
    match kind {
        Kind::Ct | Kind::Trainer => {
            let entry = data.entry_path.as_deref().context("缺少入口")?;
            ensure!(
                entry_kind(entry) == Some(kind) && data.files.iter().any(|f| f.path == entry),
                "入口与类型或文件清单不符"
            );
        }
        Kind::Text => ensure!(data.entry_path.is_none(), "文本秘籍不能包含入口"),
        Kind::Link => ensure!(
            data.entry_path.is_none() && data.files.is_empty(),
            "仅链接不能包含文件"
        ),
    }
    Ok(())
}
