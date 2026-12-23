//! Migration exports: one resource with its whole history, every resource of one game, or the
//! whole library, written as a folder a person can read and a clean library can import offline.
//!
//! The folder holds `README.md`, the index `cheats-export.json` and one v1 package per version
//! with content (`NN 资源/NN 版本/manifest.json` beside its originals), so each version can also
//! be imported on its own. The index keeps the stable IDs, history order, parents, personal
//! marks, edited notes, Trainer timing, game entries, shared defaults and favourite authors.
//! Importing rebuilds them under the same IDs, so a later Drive sync recognises them instead of
//! making copies. Local trust, local default overrides, tool paths, launch preferences,
//! compatibility marks and run copies are never written.
use super::{
    Package, UnsupportedSchema, input, store_objects, validate_package, validate_synced_version,
};
use crate::library::authors::{FavoriteAuthor, author_id};
use crate::library::catalog::{Feature, Kind, Metadata, VersionData};
use crate::library::tools::{MAX_DELAY, Timing};
use crate::library::{Library, game_title, sync::valid_id, validate_cover};
use anyhow::{Context, Result, bail, ensure};
use rusqlite::{OptionalExtension, Transaction, TransactionBehavior, params};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::fs;
use std::io::Write;
use std::path::Path;

/// The index file that marks a folder as a migration export.
pub const INDEX: &str = "cheats-export.json";
const FORMAT: &str = "game-launcher-cheats-export";
const INDEX_LIMIT: u64 = 64 * 1024 * 1024;
const COVER_LIMIT: u64 = 32 * 1024 * 1024;

/// What to export.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ExportScope {
    /// One resource with every version it has.
    Resource { resource: String },
    /// Every resource associated with one game entry.
    Game { game: i64 },
    /// Every resource that is not in the trash, with all favourite authors.
    Library,
}

impl ExportScope {
    fn name(&self) -> &'static str {
        match self {
            Self::Resource { .. } => "resource",
            Self::Game { .. } => "game",
            Self::Library => "library",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Index {
    schema_version: u32,
    format: String,
    scope: String,
    exported_unix_ms: i64,
    games: Vec<GameRecord>,
    resources: Vec<ResourceRecord>,
    defaults: Vec<DefaultRecord>,
    authors: Vec<AuthorRecord>,
}

/// A game entry as the library exchanges it, so importing it is the same entry and revision
/// a Drive sync would bring.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct GameRecord {
    entry_id: String,
    title: String,
    archived: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    added_unix_ms: Option<u64>,
    revision: i64,
    change_id: String,
    /// Relative path of the cover image, when the entry has one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    cover: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    liked: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ResourceRecord {
    id: String,
    dir: String,
    entry_id: Option<String>,
    metadata: Metadata,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    timing: Option<Timing>,
    versions: Vec<VersionRecord>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct VersionRecord {
    id: String,
    /// The package folder holding the originals. None when the version has no content.
    dir: Option<String>,
    sequence: i64,
    /// The version as collected, with its file fingerprints.
    data: VersionData,
    /// Instructions and feature notes edited after collecting.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    notes: Option<Notes>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Notes {
    instructions: String,
    features: Vec<Feature>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct DefaultRecord {
    entry_id: String,
    version_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct AuthorRecord {
    name: String,
    homepage: String,
    website: String,
    rating: u8,
    notes: String,
}

/// Counts of what an export wrote.
#[derive(Debug, Default, Clone, PartialEq, Serialize)]
pub struct Exported {
    pub games: usize,
    pub resources: usize,
    pub versions: usize,
    pub files: usize,
    pub authors: usize,
}

/// What importing a migration export did, or would do.
#[derive(Debug, Default, Clone, PartialEq, Serialize)]
pub struct Migrated {
    /// `resource`, `game` or `library`.
    pub scope: String,
    pub resources: Vec<MigratedResource>,
    pub games: Vec<MigratedGame>,
    /// Shared defaults set from the export.
    pub defaults: usize,
    /// Shared defaults left as this library already had them.
    pub kept_defaults: usize,
    /// Favourite authors added.
    pub authors: usize,
    /// Originals checked against their fingerprints.
    pub files: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct MigratedResource {
    pub id: String,
    pub name: String,
    /// `new`, `merged` (versions added to a resource already here), `duplicate` (nothing new)
    /// or `deleted` (deleted in this library; it is not brought back).
    pub status: &'static str,
    pub added_versions: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct MigratedGame {
    pub entry_id: String,
    pub title: String,
    pub game_id: i64,
    /// Created by the import, with no installation on this device yet.
    pub created: bool,
    /// Other games with the same title. They are never matched by name alone.
    pub same_title: Vec<i64>,
}

/// Folder names that read well and are valid on Windows.
fn folder(position: usize, name: &str) -> String {
    let mut cleaned: String = name
        .chars()
        .map(|c| {
            if c.is_control() || r#"<>:"/\|?*"#.contains(c) {
                '_'
            } else {
                c
            }
        })
        .take(48)
        .collect();
    while cleaned.ends_with([' ', '.']) {
        cleaned.pop();
    }
    let cleaned = cleaned.trim_start();
    if cleaned.is_empty() {
        format!("{:02}", position + 1)
    } else {
        format!("{:02} {cleaned}", position + 1)
    }
}

/// The kind a version was collected as, as Drive records it.
fn version_kind(resource: Kind, data: &VersionData) -> Kind {
    data.imported_metadata.as_ref().map_or(resource, |m| m.kind)
}

fn has_content(data: &VersionData) -> bool {
    !data.files.is_empty() || !data.text_entries.is_empty()
}

impl Library {
    /// Write `scope` into the new folder `out`. It appears complete or not at all.
    pub fn export_cheats(&self, scope: &ExportScope, out: &Path) -> Result<Exported> {
        ensure!(!out.try_exists()?, "导出目标已存在");
        let mut index = self.collect_export(scope)?;
        let stage = tempfile::tempdir_in(out.parent().context("缺少目标目录")?)?;
        let root = stage.path();
        let mut exported = Exported {
            games: index.games.len(),
            resources: index.resources.len(),
            authors: index.authors.len(),
            ..Default::default()
        };
        for game in &mut index.games {
            let cover: Option<Vec<u8>> = self.0.query_row(
                "SELECT cover FROM games JOIN entry_revisions ON game_id = games.id
                 WHERE entry_id = ?1",
                [&game.entry_id],
                |r| r.get(0),
            )?;
            if let Some(cover) = cover {
                let path = format!("games/{}.cover", game.entry_id);
                fs::create_dir_all(root.join("games"))?;
                fs::File::create_new(root.join(&path))?.write_all(&cover)?;
                game.cover = Some(path);
            }
        }
        // The position prefix keeps every folder name distinct.
        for (position, resource) in index.resources.iter_mut().enumerate() {
            resource.dir = folder(position, &resource.metadata.name);
            exported.versions += resource.versions.len();
            for (number, version) in resource.versions.iter_mut().enumerate() {
                if !has_content(&version.data) {
                    continue;
                }
                let mut label = if version.data.release.trim().is_empty() {
                    "未标版本号".to_owned()
                } else {
                    version.data.release.clone()
                };
                if version.data.personal {
                    label.push_str(" 个人修改");
                }
                let dir = format!("{}/{}", resource.dir, folder(number, &label));
                let mut data = version.data.clone();
                if let Some(notes) = &version.notes {
                    data.instructions.clone_from(&notes.instructions);
                    data.features.clone_from(&notes.features);
                }
                let path = root.join(&dir);
                fs::create_dir_all(&path)?;
                self.write_package(resource.metadata.clone(), data, &path)
                    .with_context(|| {
                        format!("无法导出「{}」的版本 {}", resource.metadata.name, label)
                    })?;
                exported.files += version.data.files.len();
                version.dir = Some(dir);
            }
        }
        let readme = self.readme(&index)?;
        fs::File::create_new(root.join("README.md"))?.write_all(readme.as_bytes())?;
        let bytes = serde_json::to_vec_pretty(&index)?;
        ensure!(bytes.len() as u64 <= INDEX_LIMIT, "导出清单超限");
        fs::File::create_new(root.join(INDEX))?.write_all(&bytes)?;
        fs::rename(root, out)?;
        Ok(exported)
    }

    fn collect_export(&self, scope: &ExportScope) -> Result<Index> {
        let entry = match scope {
            ExportScope::Game { game } => Some(
                Self::cheat_entry(&self.0, Some(*game))
                    .with_context(|| format!("找不到游戏条目 {game}"))?
                    .expect("a game was given"),
            ),
            _ => None,
        };
        let mut query = self.0.prepare(
            "SELECT id, entry_id, metadata FROM cheat_resources WHERE deleted = 0 ORDER BY rowid",
        )?;
        let rows: Vec<(String, Option<String>, String)> = query
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
            .collect::<rusqlite::Result<_>>()?;
        let mut resources = Vec::new();
        for (id, entry_id, metadata) in rows {
            let wanted = match scope {
                ExportScope::Resource { resource } => *resource == id,
                ExportScope::Game { .. } => entry_id == entry,
                ExportScope::Library => true,
            };
            if !wanted {
                continue;
            }
            let timing: Option<String> = self
                .0
                .query_row(
                    "SELECT timing FROM cheat_timing WHERE resource_id = ?1",
                    [&id],
                    |r| r.get(0),
                )
                .optional()?;
            resources.push(ResourceRecord {
                versions: self.export_versions(&id)?,
                id,
                dir: String::new(),
                entry_id,
                metadata: serde_json::from_str(&metadata)?,
                timing: timing.map(|t| serde_json::from_str(&t)).transpose()?,
            });
        }
        if let ExportScope::Resource { .. } = scope {
            ensure!(!resources.is_empty(), "找不到资源");
        }
        let versions: BTreeSet<&str> = resources
            .iter()
            .flat_map(|r| r.versions.iter().map(|v| v.id.as_str()))
            .collect();
        let mut defaults = Vec::new();
        let mut query =
            self.0.prepare("SELECT entry_id, version_id FROM cheat_defaults WHERE local = 0")?;
        let mut rows = query.query([])?;
        while let Some(row) = rows.next()? {
            let (entry_id, version_id): (String, String) = (row.get(0)?, row.get(1)?);
            if versions.contains(version_id.as_str()) {
                defaults.push(DefaultRecord {
                    entry_id,
                    version_id,
                });
            }
        }
        let entries: BTreeSet<&str> = resources
            .iter()
            .filter_map(|r| r.entry_id.as_deref())
            .chain(defaults.iter().map(|d| d.entry_id.as_str()))
            .collect();
        let mut games = Vec::new();
        for entry in entries {
            games.push(self.0.query_row(
                "SELECT title, archived, added_unix_ms, revision, change_id, liked FROM games
                 JOIN entry_revisions ON game_id = games.id WHERE entry_id = ?1",
                [entry],
                |r| {
                    Ok(GameRecord {
                        entry_id: entry.to_owned(),
                        title: r.get(0)?,
                        archived: r.get(1)?,
                        added_unix_ms: r.get(2)?,
                        revision: r.get(3)?,
                        change_id: r.get(4)?,
                        cover: None,
                        liked: r.get(5)?,
                    })
                },
            )?);
        }
        let authors = self
            .favorite_authors()?
            .into_iter()
            .filter(|a| {
                *scope == ExportScope::Library || resources.iter().any(|r| a.matches(&r.metadata))
            })
            .map(|a: FavoriteAuthor| AuthorRecord {
                name: a.name,
                homepage: a.homepage,
                website: a.website,
                rating: a.rating,
                notes: a.notes,
            })
            .collect();
        Ok(Index {
            schema_version: 1,
            format: FORMAT.into(),
            scope: scope.name().into(),
            exported_unix_ms: crate::library::trash::now_ms(),
            games,
            resources,
            defaults,
            authors,
        })
    }

    /// Every stored version, as collected, in history order, with its edited notes.
    fn export_versions(&self, resource: &str) -> Result<Vec<VersionRecord>> {
        let mut query = self.0.prepare(
            "SELECT v.id, v.data, v.sequence, n.instructions, n.features FROM cheat_versions v
             LEFT JOIN cheat_notes n ON n.version_id = v.id
             WHERE v.resource_id = ?1 ORDER BY v.sequence, v.id",
        )?;
        let mut rows = query.query([resource])?;
        let mut versions = Vec::new();
        while let Some(row) = rows.next()? {
            let data: VersionData = serde_json::from_str(row.get_ref(1)?.as_str()?)?;
            let notes = match row.get::<_, Option<String>>(3)? {
                Some(instructions) => Some(Notes {
                    instructions,
                    features: serde_json::from_str(row.get_ref(4)?.as_str()?)?,
                }),
                None => None,
            }
            .filter(|n| n.instructions != data.instructions || n.features != data.features);
            versions.push(VersionRecord {
                id: row.get(0)?,
                dir: None,
                sequence: row.get(2)?,
                data,
                notes,
            });
        }
        Ok(versions)
    }

    fn readme(&self, index: &Index) -> Result<String> {
        let time: String = self.0.query_row(
            "SELECT datetime(?1 / 1000, 'unixepoch', 'localtime')",
            [index.exported_unix_ms],
            |r| r.get(0),
        )?;
        let scope = match index.scope.as_str() {
            "resource" => "单个资源（含全部版本）",
            "game" => "按游戏",
            _ => "全库",
        };
        let mut text = String::new();
        let w = &mut text;
        writeln!(w, "# 金手指迁移导出\n")?;
        writeln!(w, "- 范围：{scope}")?;
        writeln!(w, "- 导出时间：{time}（本机时间）")?;
        writeln!(
            w,
            "- 内容：{} 款游戏、{} 份资源、{} 个版本、{} 位收藏作者\n",
            index.games.len(),
            index.resources.len(),
            index.resources.iter().map(|r| r.versions.len()).sum::<usize>(),
            index.authors.len()
        )?;
        writeln!(w, "## 导入\n")?;
        writeln!(
            w,
            "在启动器金手指页点「导入迁移包」并选中本目录，或运行 \
             `game-launcher cheats import --manifest <本目录>`。导入无需联网，资源和版本保留原 ID，\
             与已有记录合并而不重复，已删除的资源不会被恢复。\n"
        )?;
        writeln!(
            w,
            "本导出不含本机信任、本机默认覆盖、始终使用金手指启动、CE 路径、兼容性标记与运行副本。\
             导入后请在本机重新确认信任。每个版本目录也是独立的资源包，可单独导入。\n"
        )?;
        writeln!(w, "`{INDEX}` 是给启动器读的完整清单，请勿手动修改。\n")?;
        let title = |entry: &Option<String>| {
            entry.as_ref().and_then(|e| index.games.iter().find(|g| &g.entry_id == e))
        };
        let is_default = |version: &str| index.defaults.iter().any(|d| d.version_id == version);
        for resource in &index.resources {
            let m = &resource.metadata;
            let kind = match m.kind {
                Kind::Ct => "CT",
                Kind::Trainer => "Trainer",
                Kind::Text => "文本秘籍",
                Kind::Link => "仅链接",
            };
            writeln!(w, "## {}\n", m.name)?;
            writeln!(w, "- 类型：{kind}")?;
            match title(&resource.entry_id) {
                Some(game) => writeln!(w, "- 游戏：{}", game.title)?,
                None => writeln!(w, "- 游戏：未关联")?,
            }
            let author = if m.author.is_empty() { "未知" } else { &m.author };
            if m.author_url.is_empty() {
                writeln!(w, "- 作者：{author}")?;
            } else {
                writeln!(w, "- 作者：{author}（{}）", m.author_url)?;
            }
            if !m.source_url.is_empty() {
                writeln!(w, "- 来源：{}", m.source_url)?;
            }
            if !m.tags.is_empty() {
                writeln!(w, "- 标签：{}", m.tags.join("、"))?;
            }
            if !m.notes.is_empty() {
                writeln!(w, "- 备注：{}", m.notes)?;
            }
            writeln!(w, "- 目录：`{}`\n", resource.dir)?;
            for version in &resource.versions {
                let d = &version.data;
                let release = if d.release.is_empty() { "未标版本号" } else { &d.release };
                write!(w, "### {release}")?;
                if d.personal {
                    write!(w, "（个人修改）")?;
                }
                if is_default(&version.id) {
                    write!(w, " ★ 共享默认")?;
                }
                writeln!(w, "\n")?;
                if !d.game_version.is_empty() || !d.channel.is_empty() {
                    writeln!(w, "- 适用游戏：{} {}", d.channel, d.game_version)?;
                }
                if let Some(parent) = &d.parent_id
                    && let Some(p) = resource.versions.iter().find(|v| &v.id == parent)
                {
                    let release = if p.data.release.is_empty() { "未标版本号" } else { &p.data.release };
                    writeln!(w, "- 基于：{release}")?;
                }
                if let Some(dir) = &version.dir {
                    writeln!(w, "- 目录：`{dir}`")?;
                }
                if let Some(entry) = &d.entry_path {
                    writeln!(w, "- 入口：`{entry}`")?;
                }
                for file in &d.files {
                    writeln!(w, "- 文件 `{}` · SHA-256 `{}`", file.path, file.object_id)?;
                }
                let (instructions, features) = match &version.notes {
                    Some(n) => (&n.instructions, &n.features),
                    None => (&d.instructions, &d.features),
                };
                if !instructions.trim().is_empty() {
                    writeln!(w, "\n{}", instructions.trim())?;
                }
                if !features.is_empty() {
                    writeln!(w, "\n| 功能 | 原文 | 快捷键 | 备注 |\n|---|---|---|---|")?;
                    for f in features {
                        let cell = |s: &str| s.replace('|', "\\|").replace('\n', " ");
                        writeln!(
                            w,
                            "| {} | {} | {} | {} |",
                            cell(&f.zh),
                            cell(&f.original),
                            cell(&f.hotkey),
                            cell(&f.note)
                        )?;
                    }
                }
                if !d.text_entries.is_empty() {
                    writeln!(w, "\n{} 条秘籍，见目录中的 manifest.json。", d.text_entries.len())?;
                }
                writeln!(w)?;
            }
        }
        if !index.authors.is_empty() {
            writeln!(w, "## 收藏作者\n")?;
            for a in &index.authors {
                write!(w, "- {}", a.name)?;
                if !a.homepage.is_empty() {
                    write!(w, "（{}）", a.homepage)?;
                }
                if a.rating > 0 {
                    write!(w, " · {} 星", a.rating)?;
                }
                if !a.notes.is_empty() {
                    write!(w, " · {}", a.notes)?;
                }
                writeln!(w)?;
            }
        }
        Ok(text)
    }

    /// Import a migration export from `dir`. With `write` off nothing is kept: the same work
    /// is rolled back and only reported. Any failure leaves the library as it was.
    pub fn import_cheat_export(&mut self, dir: &Path, write: bool) -> Result<Migrated> {
        let dir = std::path::absolute(dir)?;
        let index = read_index(&dir)?;
        let tx = self
            .0
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let migrated = Importer {
            tx: &tx,
            root: &dir,
            index: &index,
            entries: BTreeMap::new(),
            report: Migrated {
                scope: index.scope.clone(),
                ..Default::default()
            },
        }
        .run()?;
        if write {
            tx.commit()?;
        }
        Ok(migrated)
    }
}

/// Whether `dir` is a migration export rather than a single package.
pub fn is_cheat_export(dir: &Path) -> bool {
    dir.join(INDEX).is_file()
}

fn read_index(dir: &Path) -> Result<Index> {
    let raw = input::read_disk(&dir.join(INDEX), &mut { INDEX_LIMIT })
        .context("找不到或无法读取迁移清单 cheats-export.json")?;
    let value: serde_json::Value = serde_json::from_slice(&raw)?;
    if let Some(version) = value.get("schemaVersion").filter(|v| **v != 1) {
        return Err(UnsupportedSchema(version.clone()).into());
    }
    let index: Index = serde_json::from_value(value)?;
    ensure!(index.format == FORMAT, "不是金手指迁移导出");
    ensure!(
        matches!(index.scope.as_str(), "resource" | "game" | "library"),
        "未知的导出范围"
    );
    Ok(index)
}

struct Importer<'a> {
    tx: &'a Transaction<'a>,
    root: &'a Path,
    index: &'a Index,
    /// Exported entry ID to the local entry, once resolved or created.
    entries: BTreeMap<String, String>,
    report: Migrated,
}

impl Importer<'_> {
    fn run(mut self) -> Result<Migrated> {
        let index = self.index;
        for game in &index.games {
            ensure!(valid_id(&game.entry_id) && valid_id(&game.change_id), "无效游戏条目标识");
        }
        for resource in &index.resources {
            self.resource(resource)
                .with_context(|| format!("资源「{}」", resource.metadata.name))?;
        }
        for default in &index.defaults {
            self.default(default)?;
        }
        for author in &index.authors {
            self.author(author)?;
        }
        Ok(self.report)
    }

    /// The local entry for an exported one: the same entry when it is here (or the entry it
    /// was merged into), otherwise a new game entry with the exported title and cover.
    fn entry(&mut self, exported: &str) -> Result<String> {
        if let Some(local) = self.entries.get(exported) {
            return Ok(local.clone());
        }
        let game = self
            .index
            .games
            .iter()
            .find(|g| g.entry_id == exported)
            .context("清单缺少关联的游戏条目")?;
        let tx = self.tx;
        let (game_id, local, created) = match self.existing_entry(exported)? {
            Some((game_id, local)) => (game_id, local, false),
            None => {
                ensure!(game_title(&game.title)? == game.title, "无效的游戏名称");
                ensure!(game.revision > 0, "无效的游戏条目版本");
                let cover = match &game.cover {
                    Some(path) => {
                        input::check_path(path)?;
                        let bytes =
                            input::read_disk(&self.root.join(path), &mut { COVER_LIMIT })?;
                        validate_cover(&bytes)?;
                        Some(bytes)
                    }
                    None => None,
                };
                tx.execute(
                    "INSERT INTO games (title, cover, archived, added_unix_ms, liked)
                     VALUES (?1, ?2, ?3, ?4, ?5)",
                    params![game.title, cover, game.archived, game.added_unix_ms, game.liked],
                )?;
                let game_id = tx.last_insert_rowid();
                tx.execute(
                    "INSERT INTO entries_with_possible_shared_saves VALUES (?1)",
                    [game_id],
                )?;
                // The same entry and revision a Drive sync would install, so syncing later
                // recognises it instead of creating another edit.
                tx.execute(
                    "UPDATE entry_revisions SET entry_id = ?2, revision = ?3, change_id = ?4
                     WHERE game_id = ?1",
                    params![game_id, exported, game.revision, game.change_id],
                )?;
                (game_id, exported.to_owned(), true)
            }
        };
        let same_title = if created {
            tx.prepare(
                "SELECT id FROM games WHERE id != ?1 AND lower(trim(title)) = lower(trim(?2))
                 ORDER BY id",
            )?
            .query_map(params![game_id, game.title], |r| r.get(0))?
            .collect::<rusqlite::Result<_>>()?
        } else {
            Vec::new()
        };
        self.report.games.push(MigratedGame {
            entry_id: local.clone(),
            title: game.title.clone(),
            game_id,
            created,
            same_title,
        });
        self.entries.insert(exported.to_owned(), local.clone());
        Ok(local)
    }

    /// The game and entry already here for an exported entry, following a merge of entries.
    fn existing_entry(&self, exported: &str) -> Result<Option<(i64, String)>> {
        Ok(self
            .tx
            .query_row(
                "SELECT coalesce(kept.game_id, here.game_id),
                        coalesce(kept.entry_id, here.entry_id)
                 FROM entry_revisions here
                 LEFT JOIN entry_links ON source_id = here.game_id
                 LEFT JOIN entry_revisions kept ON kept.game_id = target_id
                 WHERE here.entry_id = ?1",
                [exported],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?)
    }

    fn resource(&mut self, resource: &ResourceRecord) -> Result<()> {
        ensure!(valid_id(&resource.id), "无效资源标识");
        let m = &resource.metadata;
        ensure!(!m.name.trim().is_empty(), "资源缺少名称");
        let tx = self.tx;
        let existing: Option<(bool, String)> = tx
            .query_row(
                "SELECT deleted, metadata FROM cheat_resources WHERE id = ?1",
                [&resource.id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        let mut item = MigratedResource {
            id: resource.id.clone(),
            name: m.name.clone(),
            status: "new",
            added_versions: 0,
        };
        match existing {
            Some((true, _)) => {
                item.status = "deleted";
                self.report.resources.push(item);
                return Ok(());
            }
            Some((false, raw)) => {
                let local: Metadata = serde_json::from_str(&raw)?;
                ensure!(
                    local.kind == m.kind || local.kind == Kind::Link || m.kind == Kind::Link,
                    "与本库同一资源的类型不符"
                );
                // A source link here that gained files elsewhere takes their kind, as when
                // a package is appended to it; the fields already filled here stay.
                if local.kind == Kind::Link && m.kind != Kind::Link {
                    let mut merged = local;
                    merged.kind = m.kind;
                    merged.original_name.clone_from(&m.original_name);
                    merged.fill_missing(m);
                    if merged.source_status.is_unknown() {
                        merged.source_status = m.source_status;
                    }
                    tx.execute(
                        "UPDATE cheat_resources SET metadata = ?2 WHERE id = ?1",
                        params![resource.id, serde_json::to_string(&merged)?],
                    )?;
                }
                item.status = "duplicate";
            }
            None => {
                let entry = match &resource.entry_id {
                    Some(entry) => Some(self.entry(entry)?),
                    None => None,
                };
                tx.execute(
                    "INSERT INTO cheat_resources(id, entry_id, metadata) VALUES (?1, ?2, ?3)",
                    params![resource.id, entry, serde_json::to_string(m)?],
                )?;
                if let Some(timing) = resource.timing {
                    ensure!(m.kind == Kind::Trainer, "只有 Trainer 可以设置启动顺序");
                    if let Timing::Delay { seconds } = timing {
                        ensure!((1..=MAX_DELAY).contains(&seconds), "启动延迟超出范围");
                    }
                    tx.execute(
                        "INSERT INTO cheat_timing VALUES (?1, ?2)",
                        params![resource.id, serde_json::to_string(&timing)?],
                    )?;
                }
            }
        }
        let mut versions: Vec<&VersionRecord> = resource.versions.iter().collect();
        versions.sort_by(|a, b| (a.sequence, &a.id).cmp(&(b.sequence, &b.id)));
        for version in versions {
            if self.version(resource, version).with_context(|| {
                let release = &version.data.release;
                format!("版本 {}", if release.is_empty() { &version.id } else { release })
            })? {
                item.added_versions += 1;
            }
        }
        if item.status == "duplicate" && item.added_versions > 0 {
            item.status = "merged";
        }
        self.report.resources.push(item);
        Ok(())
    }

    /// Add one version unless it is already here. Its originals must match the fingerprints.
    fn version(&mut self, resource: &ResourceRecord, version: &VersionRecord) -> Result<bool> {
        ensure!(valid_id(&version.id), "无效版本标识");
        let tx = self.tx;
        let data = &version.data;
        let kind = version_kind(resource.metadata.kind, data);
        if has_content(data) || data.entry_path.is_some() {
            validate_synced_version(kind, data)?;
        }
        let owner: Option<String> = tx
            .query_row(
                "SELECT resource_id FROM cheat_versions WHERE id = ?1",
                [&version.id],
                |r| r.get(0),
            )
            .optional()?;
        if let Some(owner) = owner {
            ensure!(owner == resource.id, "版本已属于本库中的其他资源");
            return Ok(false);
        }
        if let Some(parent) = &data.parent_id {
            let present = tx
                .prepare("SELECT 1 FROM cheat_versions WHERE id = ?1 AND resource_id = ?2")?
                .exists(params![parent, resource.id])?;
            ensure!(present, "缺少父版本");
        }
        if !data.files.is_empty() || !data.text_entries.is_empty() {
            let dir = version.dir.as_deref().context("缺少版本目录")?;
            input::check_path(dir)?;
            let package = validate_package(&self.root.join(dir).join("manifest.json"), None)?;
            check_package(&package, kind, data)?;
            store_objects(tx, &data.files, &package.objects)?;
            self.report.files += data.files.len();
        }
        tx.execute(
            "INSERT INTO cheat_versions(id, resource_id, data, sequence) VALUES (?1, ?2, ?3, ?4)",
            params![
                version.id,
                resource.id,
                serde_json::to_string(data)?,
                version.sequence
            ],
        )?;
        if let Some(notes) = &version.notes {
            ensure!(notes.features.len() == data.features.len(), "说明与版本的功能不符");
            tx.execute(
                "INSERT INTO cheat_notes VALUES (?1, ?2, ?3)",
                params![
                    version.id,
                    notes.instructions,
                    serde_json::to_string(&notes.features)?
                ],
            )?;
        }
        Ok(true)
    }

    /// A shared default the library does not have yet. One already set here stays.
    fn default(&mut self, default: &DefaultRecord) -> Result<()> {
        let entry = match self.entries.get(&default.entry_id) {
            Some(entry) => entry.clone(),
            None => match self.existing_entry(&default.entry_id)? {
                Some((_, entry)) => entry,
                // No resource brought the game in, so nothing here can be its default.
                None => return Ok(()),
            },
        };
        let changed = self.tx.execute(
            "INSERT INTO cheat_defaults(entry_id, local, version_id)
             SELECT r.entry_id, 0, v.id FROM cheat_versions v
             JOIN cheat_resources r ON r.id = v.resource_id
             WHERE r.entry_id = ?1 AND v.id = ?2 AND r.deleted = 0
             ON CONFLICT(entry_id, local) DO NOTHING",
            params![entry, default.version_id],
        )?;
        let kept = || -> rusqlite::Result<bool> {
            self.tx
                .prepare("SELECT 1 FROM cheat_defaults WHERE entry_id = ?1 AND local = 0")?
                .exists([&entry])
        };
        if changed == 1 {
            self.report.defaults += 1;
        } else if kept()? {
            self.report.kept_defaults += 1;
        }
        Ok(())
    }

    /// A favourite not known here. One cancelled in this library stays cancelled.
    fn author(&mut self, author: &AuthorRecord) -> Result<()> {
        let name = author.name.trim();
        ensure!(!name.is_empty() && author.rating <= 5, "收藏作者无效");
        let added = self.tx.execute(
            "INSERT INTO cheat_authors(id, name, homepage, website, rating, notes, position)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6,
                 (SELECT coalesce(max(position), -1) + 1 FROM cheat_authors))
             ON CONFLICT(id) DO NOTHING",
            params![
                author_id(name, &author.homepage),
                name,
                author.homepage.trim(),
                author.website.trim(),
                author.rating,
                author.notes.trim()
            ],
        )?;
        self.report.authors += added;
        Ok(())
    }
}

/// The package read from disk must hold exactly the version the index describes.
fn check_package(package: &Package, kind: Kind, data: &VersionData) -> Result<()> {
    let read = &package.data;
    if package.metadata.kind != kind
        || read.files != data.files
        || read.entry_path != data.entry_path
        || read.text_entries != data.text_entries
    {
        bail!("原件与清单中的指纹不符，导出包可能已被修改或损坏");
    }
    Ok(())
}
