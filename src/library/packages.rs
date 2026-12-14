//! Inert, in-memory snapshots. Only a validated snapshot can enter the catalog.
use super::{Library, catalog::*};
use anyhow::{Context, Result, ensure};
use rusqlite::{OptionalExtension, TransactionBehavior, params};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, fs, io::Write, path::Path};

mod copies;
mod input;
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

fn digest(bytes: &[u8]) -> String {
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
                    && ["https://", "http://"].iter().any(|s| self
                        .source_url
                        .strip_prefix(s)
                        .is_some_and(|u| !u.is_empty() && !u.contains(char::is_whitespace))),
                "仅链接需要来源且不能包含文件"
            ),
        }
        Ok(())
    }
}

fn infer(name: &str, mut files: Vec<String>, entry: Option<&str>) -> Result<Manifest> {
    files.sort();
    let mut candidates = files.iter().filter(|p| entry_kind(p).is_some());
    let chosen = if let Some(entry) = entry {
        Some(entry.to_owned())
    } else {
        let first = candidates.next().cloned();
        ensure!(candidates.next().is_none(), "请选择入口");
        first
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
    if !directory && name.to_lowercase().ends_with(".zip") {
        let mut contents = input::archive(&path)?;
        let readme = contents
            .remove("README.md")
            .map(String::from_utf8)
            .transpose()?;
        if let Some(raw) = contents.remove("manifest.json") {
            ensure!(raw.len() <= MANIFEST_LIMIT, "清单超限");
            let m: Manifest = serde_json::from_slice(&raw)?;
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
        serde_json::from_slice::<Manifest>(&read_disk(&manifest, &mut (MANIFEST_LIMIT as u64))?)?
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
            content: std::str::from_utf8(&contents[&m.files[0]])?.into(),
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
        package.data.imported_metadata = Some(package.metadata.clone());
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
    pub fn import_package(&mut self, package: &Package) -> Result<String> {
        let tx = self
            .0
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let entry = Self::cheat_entry(&tx, package.game_id)?;
        let metadata = serde_json::to_string(&package.metadata)?;
        let mut version = std::borrow::Cow::Borrowed(&package.data);
        let source_only =
            package.metadata.kind == Kind::Link && package.data == VersionData::default();
        let id = if let Some(id) = &package.resource_id {
            let (current, raw): (Option<String>, String) = tx.query_row(
                "SELECT entry_id,metadata FROM cheat_resources WHERE id=?1",
                [id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )?;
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
                tx.execute(
                    "UPDATE cheat_resources SET metadata=?2 WHERE id=?1",
                    params![id, serde_json::to_string(&merged)?],
                )?;
            }
            id.clone()
        } else {
            // Version snapshots include the original metadata, even for explicit appends.
            let data = serde_json::to_string(version.as_ref())?;
            let existing: Option<String> = tx.query_row(
                "SELECT r.id FROM cheat_resources r LEFT JOIN cheat_versions v ON r.id=v.resource_id
                 WHERE r.entry_id IS ?1 AND (v.data=?3 OR (v.id IS NULL AND ?4 AND r.metadata=?2))",
                params![entry,metadata,data,source_only], |r| r.get(0)).optional()?;
            if let Some(id) = existing {
                return Ok(id);
            }
            tx.query_row(
                "INSERT INTO cheat_resources(entry_id,metadata) VALUES(?1,?2) RETURNING id",
                params![entry, metadata],
                |r| r.get(0),
            )?
        };
        store_objects(&tx, &version.files, &package.objects)?;
        let data = serde_json::to_string(version.as_ref())?;
        if !source_only
            && !tx
                .prepare("SELECT 1 FROM cheat_versions WHERE resource_id=?1 AND data=?2")?
                .exists(params![id, data])?
        {
            Self::insert_version(&tx, &id, package.metadata.kind, &version)?;
        }
        tx.commit()?;
        Ok(id)
    }

    fn read_original(&self, file: &FileRef) -> Result<Vec<u8>> {
        let bytes: Vec<u8> = self
            .0
            .query_row(
                "SELECT bytes FROM cheat_objects WHERE id=?1",
                [&file.object_id],
                |r| r.get(0),
            )
            .context("原件缺失或无法读取")?;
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
        let metadata = data.imported_metadata.unwrap_or(metadata);
        ensure!(!out.try_exists()?, "导出目标已存在");
        let stage = tempfile::tempdir_in(out.parent().context("缺少目标目录")?)?;
        self.write_originals(&data.files, stage.path())?;
        let files = data.files.into_iter().map(|file| file.path).collect();
        let m = Manifest {
            schema_version: 1,
            name: metadata.name,
            kind: metadata.kind,
            original_name: metadata.original_name,
            files,
            entry: data.entry_path,
            author: metadata.author,
            author_url: metadata.author_url,
            source_url: metadata.source_url,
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
        };
        if let Some(readme) = data.readme {
            fs::File::create_new(stage.path().join("README.md"))?.write_all(readme.as_bytes())?;
        }
        m.validate()?;
        fs::File::create_new(stage.path().join("manifest.json"))?
            .write_all(&m.portable_bytes()?)?;
        fs::rename(stage.path(), out)?;
        Ok(())
    }
}
