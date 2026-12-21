//! Cheat commands ported from `desktop/src/cheats.rs`.
//!
//! Complex payloads cross the nshm boundary as JSON values whose shapes match
//! the old Tauri commands, so the TS logic and interfaces ported from `ui/`
//! keep working. `Desktop` methods in `lib.rs` are thin wrappers around these.

use anyhow::Result;
use game_launcher::{
    Availability, Conflict, Library, agent,
    authors::FavoriteAuthor,
    catalog::{Defaults, Feature, Kind, Metadata, Scope, TextEntry, Version},
    compatibility::{Compatibility, CompatibilityMark, GameBuild},
    packages::{
        self, Duplicate, EntryRequired, Package, Revision,
        migration::{self, ExportScope, Exported},
    },
    tools::{self, Timing},
    trash::TrashedCheat,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Serialize)]
pub struct Catalog {
    games: Vec<Entry>,
    resources: Vec<Item>,
    authors: Vec<FavoriteAuthor>,
    trash: Vec<TrashedCheat>,
    trash_days: u32,
}

#[derive(Serialize)]
struct Entry {
    id: i64,
    title: String,
    archived: bool,
    entry_id: String,
    defaults: Defaults,
    conflicts: Vec<Conflict>,
}

#[derive(Serialize)]
struct Item {
    id: String,
    entry_id: Option<String>,
    metadata: Metadata,
    versions: Vec<Version>,
    /// Whether each version's originals have all arrived. Only complete ones can be opened.
    availability: BTreeMap<String, Availability>,
    /// The game build this resource is linked to, as read for this device.
    build: Option<GameBuild>,
    /// The player's mark for each version against that build.
    compatibility: BTreeMap<String, Value>,
    /// Trainers only.
    timing: Option<Timing>,
    /// Pending choices for this resource and the notes of its versions.
    conflicts: Vec<Conflict>,
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Change {
    Associate {
        resource: String,
        game: Option<i64>,
    },
    Default {
        game: i64,
        scope: Scope,
        version: Option<String>,
    },
    Source {
        resource: String,
        url: String,
    },
    Add {
        game: Option<i64>,
        name: String,
        url: String,
    },
    NewText {
        game: Option<i64>,
        name: String,
        entries: Vec<TextEntry>,
    },
    /// Saved as a personal version of `parent`.
    EditText {
        resource: String,
        parent: String,
        entries: Vec<TextEntry>,
    },
    Timing {
        resource: String,
        timing: Timing,
    },
    /// Edit a version's instructions and feature hotkeys; the originals stay as collected.
    Notes {
        version: String,
        instructions: String,
        features: Vec<Feature>,
    },
    /// Move to the trash on every device.
    Delete {
        resource: String,
    },
    /// Take a resource out of the trash with its association and defaults.
    Restore {
        resource: String,
    },
    /// Delete a resource in the trash permanently, on every device. The UI confirms first.
    Purge {
        resource: String,
    },
    /// Days a deleted resource stays in the trash.
    TrashDays {
        days: u32,
    },
    /// Keep one candidate of a field two devices changed differently.
    Resolve {
        record: String,
        path: String,
        choice: usize,
    },
    /// The player's compatibility mark for one version, or None to clear it.
    Compatibility {
        game: i64,
        version: String,
        state: Option<CompatibilityMark>,
    },
    /// Add or restore a favourite author. Only ordering and prompt text change.
    FavoriteAuthor {
        name: String,
        homepage: String,
    },
    /// The website, rating (0–5) and notes of a favourite; its identity stays fixed.
    EditAuthor {
        id: String,
        website: String,
        rating: u8,
        notes: String,
    },
    /// Cancel a favourite; the deletion marker travels to other devices.
    RemoveAuthor {
        id: String,
    },
    /// Move a favourite up (negative) or down (positive) in the search order.
    MoveAuthor {
        id: String,
        direction: i64,
    },
}

/// One dropped or pasted input. Files are only read, never opened or run.
#[derive(Deserialize)]
pub struct Source {
    path: Option<PathBuf>,
    url: Option<String>,
    entry: Option<String>,
}

#[derive(Serialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum Preview {
    ChooseEntry {
        candidates: Vec<String>,
        files: Vec<String>,
    },
    Ready {
        fingerprint: String,
        kind: Kind,
        entry: Option<String>,
        files: Vec<(String, usize)>,
        readme: Option<String>,
        features: usize,
        revision: Revision,
        game: Option<i64>,
        resource: Option<String>,
        duplicates: Vec<Duplicate>,
    },
}

#[derive(Deserialize)]
pub struct Import {
    source: Source,
    fingerprint: String,
    revision: Revision,
    game: Option<i64>,
    resource: Option<String>,
}

enum Loaded {
    Package(Box<Package>),
    ChooseEntry(EntryRequired),
}

fn load(source: &Source) -> Result<Loaded> {
    if let Some(path) = &source.path
        && path.is_dir()
        && migration::is_cheat_export(path)
    {
        anyhow::bail!("这是金手指迁移导出，请使用「导入迁移包」");
    }
    let result = match (&source.path, &source.url) {
        (Some(path), None) => packages::validate_package(path, source.entry.as_deref()),
        (None, Some(url)) => packages::validate_link(source_url(url)?),
        _ => anyhow::bail!("请选择一个文件、目录或链接"),
    };
    match result {
        Ok(package) => Ok(Loaded::Package(Box::new(package))),
        Err(error) => match error.downcast::<EntryRequired>() {
            Ok(required) => Ok(Loaded::ChooseEntry(required)),
            Err(error) => Err(error),
        },
    }
}

fn preview(library: &Library, loaded: Loaded) -> Result<Preview> {
    let package = match loaded {
        Loaded::Package(package) => package,
        Loaded::ChooseEntry(EntryRequired { candidates, files }) => {
            return Ok(Preview::ChooseEntry { candidates, files });
        }
    };
    let (game, resource) = package.target();
    let version = package.version();
    Ok(Preview::Ready {
        fingerprint: package.fingerprint(),
        kind: package.metadata().kind,
        entry: version.entry_path.clone(),
        files: package
            .file_sizes()
            .into_iter()
            .map(|(path, size)| (path.to_owned(), size))
            .collect(),
        readme: version.readme.clone(),
        features: version.features.len(),
        revision: Revision::from(package.as_ref()),
        game,
        resource: resource.map(Into::into),
        duplicates: library.package_duplicates(&package)?,
    })
}

fn import_loaded(library: &mut Library, loaded: Loaded, request: Import) -> Result<String> {
    let Loaded::Package(mut package) = loaded else {
        anyhow::bail!("请选择入口");
    };
    anyhow::ensure!(
        package.fingerprint() == request.fingerprint,
        "内容在预览后发生变化，请重新预览"
    );
    package.revise(request.revision)?;
    package.retarget(request.game, request.resource);
    library.import_package(&package)
}

fn import(library: &mut Library, request: Import) -> Result<String> {
    let loaded = load(&request.source)?;
    import_loaded(library, loaded, request)
}

/// The compatibility mark in the shape `ui/cheat-library.ts` reads: the time is `verifiedAt`.
fn compatibility_value(mark: &Compatibility) -> Result<Value> {
    let mut value = serde_json::to_value(mark)?;
    if let Some(object) = value.as_object_mut()
        && let Some(time) = object.remove("verifiedUnixMs")
    {
        object.insert("verifiedAt".into(), time);
    }
    Ok(value)
}

fn catalog(library: &Library) -> Result<Catalog> {
    let conflicts = library.cheat_conflicts()?;
    let pending = |records: &[String]| -> Vec<Conflict> {
        conflicts
            .iter()
            .filter(|c| records.contains(&c.record))
            .cloned()
            .collect()
    };
    let mut games = Vec::new();
    for archived in [false, true] {
        for game in library.browse(archived, false)? {
            let entry_id = library.shared_entry_id(game.id)?;
            games.push(Entry {
                id: game.id,
                title: game.title,
                archived,
                conflicts: pending(&[format!("default/{entry_id}")]),
                entry_id,
                defaults: library.cheat_defaults(game.id)?,
            });
        }
    }
    let resources = library.cheat_resources()?;
    let game_ids: HashMap<&str, i64> = games
        .iter()
        .map(|game| (game.entry_id.as_str(), game.id))
        .collect();
    let game_of = |entry: &str| game_ids.get(entry).copied();
    // One read per game, and only for games that have resources to compare against.
    let builds = library.game_builds(
        resources
            .iter()
            .filter_map(|resource| resource.entry_id.as_deref().and_then(game_of)),
    )?;
    let mut items = Vec::new();
    for resource in resources {
        let game = resource.entry_id.as_deref().and_then(game_of);
        let build = game.and_then(|game| builds.get(&game).cloned());
        let versions = library.cheat_versions(&resource.id)?;
        let availability = versions
            .iter()
            .map(|v| Ok((v.id.clone(), library.cheat_availability(&v.id)?)))
            .collect::<Result<_>>()?;
        let compatibility = versions
            .iter()
            .map(|v| {
                let mark = match (game, &build) {
                    (Some(game), Some(build)) => {
                        library.cheat_compatibility(game, &v.id, build)?
                    }
                    _ => Compatibility::unverified(),
                };
                Ok((v.id.clone(), compatibility_value(&mark)?))
            })
            .collect::<Result<_>>()?;
        let records: Vec<String> = std::iter::once(format!("resource/{}", resource.id))
            .chain(versions.iter().map(|v| format!("note/{}", v.id)))
            .collect();
        items.push(Item {
            conflicts: pending(&records),
            versions,
            availability,
            build,
            compatibility,
            timing: match resource.metadata.kind {
                Kind::Trainer => Some(library.trainer_timing(&resource.id)?),
                _ => None,
            },
            id: resource.id,
            entry_id: resource.entry_id,
            metadata: resource.metadata,
        });
    }
    Ok(Catalog {
        games,
        resources: items,
        authors: library.favorite_authors()?,
        trash: library.cheat_trash()?,
        trash_days: library.cheat_trash_days()?,
    })
}

fn source_url(url: &str) -> Result<&str> {
    let url = url.trim();
    anyhow::ensure!(
        url::Url::parse(url)
            .is_ok_and(|parsed| parsed.has_host() && matches!(parsed.scheme(), "https" | "http")),
        "请填写完整的 HTTP 或 HTTPS 来源链接"
    );
    Ok(url)
}

fn apply(library: &mut Library, change: Change) -> Result<()> {
    match change {
        Change::Associate { resource, game } => library.associate_cheat(&resource, game),
        Change::Default {
            game,
            scope,
            version,
        } => library.set_cheat_default(game, scope, version.as_deref()),
        Change::Source { resource, url } => {
            library.update_cheat_source(&resource, source_url(&url)?)
        }
        Change::Add { game, name, url } => {
            let mut metadata = packages::validate_link(source_url(&url)?)?
                .metadata()
                .clone();
            metadata.name = name.trim().into();
            library.create_cheat(&metadata, game)?;
            Ok(())
        }
        Change::EditText {
            resource,
            parent,
            entries,
        } => library
            .edit_text_version(&resource, &parent, &entries)
            .map(drop),
        Change::NewText {
            game,
            name,
            entries,
        } => {
            let mut package = packages::validate_text(&name, entries)?;
            package.retarget(game, None);
            library.import_package(&package).map(drop)
        }
        Change::Timing { resource, timing } => library.set_trainer_timing(&resource, timing),
        Change::Notes {
            version,
            instructions,
            features,
        } => library.edit_cheat_notes(&version, &instructions, &features),
        Change::Delete { resource } => library.delete_cheat(&resource),
        Change::Restore { resource } => library.restore_cheat(&resource),
        Change::Purge { resource } => library.purge_cheat(&resource),
        Change::TrashDays { days } => library.set_cheat_trash_days(days),
        Change::Resolve {
            record,
            path,
            choice,
        } => library.resolve_cheat_conflict(&record, &path, choice),
        Change::Compatibility {
            game,
            version,
            state,
        } => library.set_cheat_compatibility(game, &version, state),
        Change::FavoriteAuthor { name, homepage } => {
            library.favorite_author(&name, &homepage).map(drop)
        }
        Change::EditAuthor {
            id,
            website,
            rating,
            notes,
        } => library.update_favorite_author(&id, &website, rating, &notes),
        Change::RemoveAuthor { id } => library.remove_favorite_author(&id),
        Change::MoveAuthor { id, direction } => library.move_favorite_author(&id, direction),
    }
}

/// What the player sees before confirming local trust.
#[derive(Serialize)]
pub struct TrustReview {
    author: String,
    author_url: String,
    source_url: String,
    fingerprint: String,
    entry: String,
    files: Vec<String>,
    trusted: bool,
}

fn review_trust(library: &Library, resource: &str, version: &str) -> Result<TrustReview> {
    let copy = library.create_runtime_copy(resource, version)?;
    let review = library.review_copy(&copy)?;
    let files = library
        .cheat_versions(resource)?
        .into_iter()
        .find(|v| v.id == version)
        .map(|v| v.data.files.into_iter().map(|f| f.path).collect())
        .unwrap_or_default();
    copy.discard()?;
    Ok(TrustReview {
        author: review.metadata.author,
        author_url: review.metadata.author_url,
        source_url: review.metadata.source_url,
        fingerprint: review.fingerprint,
        entry: review.entry,
        files,
        trusted: review.trusted,
    })
}

/// Confirm only the fingerprint the player saw; a fresh copy must still match it.
fn confirm_trust(
    library: &Library,
    resource: &str,
    version: &str,
    fingerprint: &str,
) -> Result<()> {
    let copy = library.create_runtime_copy(resource, version)?;
    library.confirm_copy(&copy, fingerprint)?;
    copy.discard()
}

/// The result of a dry run: everything a launch would use, nothing started.
#[derive(Serialize)]
pub struct ToolCheck {
    program: PathBuf,
    args: Vec<String>,
    timing: Timing,
}

fn check_tool(
    library: &Library,
    resource: &str,
    version: &str,
    clues: &tools::Clues,
) -> Result<ToolCheck> {
    let launch = library.prepare_tool(resource, version, clues)?;
    // Report the table by name: the runtime copy is removed right after this check.
    let args = launch
        .args
        .iter()
        .map(|arg| {
            PathBuf::from(arg)
                .file_name()
                .map_or_else(String::new, |n| n.to_string_lossy().into_owned())
        })
        .collect();
    let program = if launch.program.starts_with(launch.directory()) {
        launch.program.strip_prefix(launch.directory())?.to_owned()
    } else {
        launch.program.clone()
    };
    let check = ToolCheck {
        program,
        args,
        timing: launch.timing,
    };
    launch.discard()?;
    Ok(check)
}

/// Windows-safe folder name for an export.
fn export_name(label: &str) -> String {
    let cleaned: String = label
        .chars()
        .map(|c| {
            if c.is_control() || r#"<>:"/\|?*"#.contains(c) {
                '_'
            } else {
                c
            }
        })
        .take(60)
        .collect();
    format!("金手指导出 · {}", cleaned.trim().trim_end_matches(['.', ' ']))
}

/// A new folder under `parent`, never an existing one.
fn export_target(
    library: &Library,
    scope: &ExportScope,
    parent: &Path,
) -> Result<PathBuf> {
    anyhow::ensure!(parent.is_dir(), "请选择现有的文件夹");
    let label = match scope {
        ExportScope::Resource { resource } => library
            .cheat_resources()?
            .into_iter()
            .find(|r| &r.id == resource)
            .map(|r| r.metadata.name)
            .ok_or_else(|| anyhow::anyhow!("找不到资源"))?,
        // Entries without an installation on this device have no game details.
        ExportScope::Game { game } => [false, true]
            .into_iter()
            .map(|archived| library.browse(archived, false))
            .collect::<Result<Vec<_>>>()?
            .into_iter()
            .flatten()
            .find(|g| g.id == *game)
            .map(|g| g.title)
            .ok_or_else(|| anyhow::anyhow!("找不到游戏 {game}"))?,
        ExportScope::Library => "全库".into(),
    };
    let base = export_name(&label);
    for n in 1..1000 {
        let name = if n == 1 {
            base.clone()
        } else {
            format!("{base} ({n})")
        };
        let path = parent.join(name);
        if !path.try_exists()? {
            return Ok(path);
        }
    }
    anyhow::bail!("导出位置已有太多同名文件夹")
}

#[derive(Serialize)]
pub struct ExportDone {
    output: PathBuf,
    exported: Exported,
}

fn export_into(
    library: &Library,
    scope: &ExportScope,
    parent: &Path,
) -> Result<ExportDone> {
    let output = export_target(library, scope, parent)?;
    let exported = library.export_cheats(scope, &output)?;
    Ok(ExportDone { output, exported })
}

/// The filled prompts plus the fields they were built from, so the form shows what the launcher
/// filled and the player can correct it before copying.
#[derive(Serialize)]
pub struct Prompts {
    fields: game_launcher::prompts::Fields,
    report: agent::Report,
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64)
}

fn to_value<T: Serialize>(value: &T) -> Result<Value> {
    Ok(serde_json::to_value(value)?)
}

// ---------------------------------------------------------------------------
// JSON entry points for `Desktop` methods.
// ---------------------------------------------------------------------------

pub fn catalog_value(dir: &Path) -> Result<Value> {
    let mut library = Library::open(dir)?;
    // What has outlived the retention period goes before the trash is shown.
    // A resource that cannot be reclaimed stays in the trash and is tried again;
    // the library still opens.
    if let Err(error) = library.purge_expired_cheats(now_ms()) {
        crate::logs::warn("cheats", &format!("回收站到期清理失败 · {error:#}"));
    }
    to_value(&catalog(&library)?)
}

pub fn prompts_value(
    dir: &Path,
    templates: &[String],
    game: Option<i64>,
    fields: &BTreeMap<String, String>,
) -> Result<Value> {
    let library = Library::open(dir)?;
    let ids: Vec<&str> = templates.iter().map(String::as_str).collect();
    let overrides: Vec<(String, String)> = fields
        .iter()
        .map(|(key, value)| (key.clone(), value.clone()))
        .collect();
    let (fields, report) = agent::draft(&library, &ids, game, &overrides)?;
    to_value(&Prompts { fields, report })
}

pub fn change_value(dir: &Path, change: Value) -> Result<()> {
    let change: Change = serde_json::from_value(change)?;
    let mut library = Library::open(dir)?;
    apply(&mut library, change)
}

pub fn inspect(dir: &Path, resource: &str, version: &str) -> Result<bool> {
    Library::open(dir)?.inspect_originals(resource, version)
}

pub fn engine_status(dir: &Path) -> Result<Value> {
    to_value(&Library::open(dir)?.cheat_engine(&tools::system_clues())?)
}

pub fn choose_engine(dir: &Path, path: Option<&Path>) -> Result<Value> {
    let library = Library::open(dir)?;
    library.choose_cheat_engine(path)?;
    to_value(&library.cheat_engine(&tools::system_clues())?)
}

pub fn open_engine_site() -> std::result::Result<(), String> {
    std::process::Command::new("rundll32.exe")
        .args(["url.dll,FileProtocolHandler", tools::CE_SITE])
        .spawn()
        .map(|_| ())
        .map_err(|_| "无法打开 Cheat Engine 官网".into())
}

pub fn review_trust_value(dir: &Path, resource: &str, version: &str) -> Result<Value> {
    let library = Library::open(dir)?;
    to_value(&review_trust(&library, resource, version)?)
}

pub fn confirm_trust_value(
    dir: &Path,
    resource: &str,
    version: &str,
    fingerprint: &str,
) -> Result<()> {
    let library = Library::open(dir)?;
    confirm_trust(&library, resource, version, fingerprint)
}

pub fn revoke_trust_value(dir: &Path, fingerprint: &str) -> Result<()> {
    Library::open(dir)?.revoke_trust(fingerprint)
}

pub fn check_tool_value(dir: &Path, resource: &str, version: &str) -> Result<Value> {
    let library = Library::open(dir)?;
    to_value(&check_tool(&library, resource, version, &tools::system_clues())?)
}

pub fn plan_value(dir: &Path, id: i64) -> Result<Value> {
    to_value(&Library::open(dir)?.cheat_plan(id)?)
}

pub fn set_preference_value(dir: &Path, id: i64, always: bool) -> Result<Value> {
    let library = Library::open(dir)?;
    library.set_cheat_preference(id, always)?;
    to_value(&library.cheat_plan(id)?)
}

pub fn history_value(dir: &Path, id: i64) -> Result<Value> {
    to_value(&Library::open(dir)?.cheat_history(id)?)
}

pub fn preview_value(dir: &Path, source: Value) -> Result<Value> {
    let source: Source = serde_json::from_value(source)?;
    let loaded = load(&source)?;
    let library = Library::open(dir)?;
    to_value(&preview(&library, loaded)?)
}

pub fn import_value(dir: &Path, request: Value) -> Result<String> {
    let request: Import = serde_json::from_value(request)?;
    let mut library = Library::open(dir)?;
    import(&mut library, request)
}

pub fn export_value(dir: &Path, scope: Value, folder: &str) -> Result<Value> {
    let scope: ExportScope = serde_json::from_value(scope)?;
    let library = Library::open(dir)?;
    to_value(&export_into(&library, &scope, Path::new(folder))?)
}

pub fn import_export_value(dir: &Path, path: &str, write: bool) -> Result<Value> {
    let mut library = Library::open(dir)?;
    to_value(&library.import_cheat_export(Path::new(path), write)?)
}

pub fn agent_settings_value(dir: &Path) -> Result<Value> {
    to_value(&game_launcher::agent_run::load_template(dir))
}

pub fn save_agent_settings_value(dir: &Path, command: &str) -> Result<Value> {
    game_launcher::agent_run::save_command(dir, command)?;
    to_value(&game_launcher::agent_run::load_template(dir))
}

pub fn detect_agents_value() -> Result<Value> {
    to_value(&game_launcher::agent_run::detect())
}

pub fn agent_prepare_value(dir: &Path, game: i64) -> Result<Value> {
    to_value(&agent::session::prepare(dir, game))
}

pub fn agent_view_value() -> Result<Value> {
    to_value(&agent::session::view())
}

pub fn agent_start_value() -> Result<Value> {
    to_value(&agent::session::start())
}

pub fn agent_cancel_value() -> Result<Value> {
    agent::session::cancel();
    to_value(&agent::session::view())
}

pub fn agent_discard_value() -> Result<Value> {
    agent::session::discard();
    to_value(&agent::session::view())
}

/// Reveals a directory in Explorer. Nothing else is opened.
pub fn reveal(directory: Option<String>) -> std::result::Result<(), String> {
    let directory = directory.ok_or_else(|| "还没有运行目录".to_string())?;
    let directory = PathBuf::from(directory);
    std::fs::create_dir_all(&directory).map_err(|error| error.to_string())?;
    std::process::Command::new("explorer.exe")
        .arg(&directory)
        .spawn()
        .map(|_| ())
        .map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use game_launcher::{
        Installation,
        catalog::{Kind, VersionData},
        compatibility::{CompatibilityReason, CompatibilityState},
    };

    fn add_game(db: &mut Library, dir: &Path) -> Result<i64> {
        let exe = dir.join("Game.exe");
        std::fs::write(&exe, "one")?;
        Ok(db
            .add(
                "游戏".into(),
                Installation {
                    executable: exe,
                    args: vec![],
                    working_directory: None,
                    save_directory: None,
                },
                None,
            )?
            .id)
    }

    #[test]
    fn catalog_preserves_history_and_choices_and_rejects_invalid_source_changes() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let mut db = Library::open(dir.path())?;
        let game = add_game(&mut db, dir.path())?;
        apply(
            &mut db,
            Change::Add {
                name: "资源".into(),
                url: "https://example.org".into(),
                game: None,
            },
        )?;
        let resource = catalog(&db)?.resources.remove(0).id;
        apply(
            &mut db,
            Change::Associate {
                resource: resource.clone(),
                game: Some(game),
            },
        )?;
        let first = db.append_cheat_version(&resource, Kind::Text, &VersionData::default())?;
        let second = db.append_cheat_version(
            &resource,
            Kind::Text,
            &VersionData {
                release: "2".into(),
                ..Default::default()
            },
        )?;
        for (scope, version) in [(Scope::Local, &first), (Scope::Shared, &second)] {
            apply(
                &mut db,
                Change::Default {
                    game,
                    scope,
                    version: Some(version.clone()),
                },
            )?;
        }
        let source = |url: &str| Change::Source {
            resource: resource.clone(),
            url: url.into(),
        };
        apply(&mut db, source("https://example.org/new"))?;
        assert!(apply(&mut db, source("https:///")).is_err());
        drop(db);
        let mut db = Library::open(dir.path())?;
        let snapshot = catalog(&db)?;
        assert_eq!(
            snapshot.resources[0].metadata.source_url,
            "https://example.org/new"
        );
        assert_eq!(snapshot.resources[0].versions.len(), 2);
        assert_eq!(snapshot.games[0].defaults.effective(), Some(first.as_str()));
        apply(
            &mut db,
            Change::Default {
                game,
                scope: Scope::Local,
                version: None,
            },
        )?;
        assert_eq!(
            catalog(&db)?.games[0].defaults.effective(),
            Some(second.as_str())
        );
        apply(
            &mut db,
            Change::Associate {
                resource,
                game: None,
            },
        )?;
        assert!(
            apply(
                &mut db,
                Change::Default {
                    game,
                    scope: Scope::Shared,
                    version: Some(second)
                }
            )
            .is_err()
        );
        let snapshot = catalog(&db)?;
        assert!(snapshot.resources[0].entry_id.is_none());
        assert_eq!(snapshot.games[0].defaults.effective(), None);
        Ok(())
    }

    #[test]
    fn catalog_reports_compatibility_in_the_ui_shape_and_can_mark_versions() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let mut db = Library::open(dir.path())?;
        let game = add_game(&mut db, dir.path())?;
        let package = dir.path().join("package");
        std::fs::create_dir_all(&package)?;
        std::fs::write(package.join("T.CT"), "<CheatTable/>")?;
        std::fs::write(
            package.join("manifest.json"),
            serde_json::json!({
                "schemaVersion": 1, "gameId": game, "name": "表", "type": "ct",
                "files": ["T.CT"], "entry": "T.CT"
            })
            .to_string(),
        )?;
        let resource = db.import_package(&packages::validate_package(&package, None)?)?;
        let version = db.cheat_versions(&resource)?.remove(0).id;
        apply(
            &mut db,
            Change::Compatibility {
                game,
                version: version.clone(),
                state: Some(CompatibilityMark::Verified),
            },
        )?;

        let snapshot = to_value(&catalog(&db)?)?;
        let item = &snapshot["resources"][0];
        assert_eq!(item["build"]["unreadable"], Value::Null);
        assert_eq!(item["compatibility"][&version]["state"], "verified");
        assert!(item["compatibility"][&version]["verifiedAt"].is_number());
        assert!(item["compatibility"][&version].get("verifiedUnixMs").is_none());

        // The same reported version, different file content: the catalog asks for review.
        std::fs::write(dir.path().join("Game.exe"), "two")?;
        let snapshot = to_value(&catalog(&db)?)?;
        let mark = &snapshot["resources"][0]["compatibility"][&version];
        assert_eq!(mark["state"], "stale");
        assert_eq!(mark["reason"], "game_file_changed");

        apply(
            &mut db,
            Change::Compatibility {
                game,
                version: version.clone(),
                state: None,
            },
        )?;
        let snapshot = to_value(&catalog(&db)?)?;
        assert_eq!(
            snapshot["resources"][0]["compatibility"][&version]["state"],
            "unverified"
        );
        Ok(())
    }

    #[test]
    fn compatibility_reasons_survive_the_json_shape() -> Result<()> {
        let mark = Compatibility {
            state: CompatibilityState::Stale,
            reason: Some(CompatibilityReason::GameFileChanged),
            verified_unix_ms: Some(42),
            verified_game_version: Some("1.03".into()),
        };
        let value = compatibility_value(&mark)?;
        assert_eq!(value["verifiedAt"], 42);
        assert_eq!(value["verifiedGameVersion"], "1.03");
        Ok(())
    }

    #[test]
    fn cancelled_or_stale_previews_leave_the_library_unchanged() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let mut db = Library::open(dir.path())?;
        let tree = dir.path().join("工具");
        std::fs::create_dir(&tree)?;
        std::fs::write(tree.join("a.exe"), "inert")?;
        std::fs::write(tree.join("b.CT"), "inert")?;
        let mut source = Source {
            path: Some(tree.clone()),
            url: None,
            entry: None,
        };
        let Preview::ChooseEntry { candidates, .. } = preview(&db, load(&source)?)? else {
            panic!("expected entry choice");
        };
        assert_eq!(candidates, ["a.exe", "b.CT"]);
        source.entry = Some("b.CT".into());
        let Preview::Ready {
            fingerprint,
            revision,
            duplicates,
            ..
        } = preview(&db, load(&source)?)?
        else {
            panic!("expected preview");
        };
        assert!(duplicates.is_empty());
        assert!(catalog(&db)?.resources.is_empty());
        std::fs::write(tree.join("b.CT"), "changed")?;
        let request = |fingerprint: &str| Import {
            source: Source {
                path: Some(tree.clone()),
                url: None,
                entry: Some("b.CT".into()),
            },
            fingerprint: fingerprint.into(),
            revision: Revision {
                name: "修订".into(),
                ..revision.clone()
            },
            game: None,
            resource: None,
        };
        let stale = import(&mut db, request(&fingerprint)).unwrap_err();
        assert!(format!("{stale:#}").contains("重新预览"));
        assert!(catalog(&db)?.resources.is_empty());
        let Preview::Ready { fingerprint, .. } = preview(&db, load(&source)?)? else {
            panic!("expected preview");
        };
        let id = import(&mut db, request(&fingerprint))?;
        let resource = catalog(&db)?.resources.remove(0);
        assert_eq!((resource.id, resource.metadata.name), (id, "修订".into()));
        Ok(())
    }

    #[test]
    fn exports_go_to_new_named_folders_and_are_not_previewed_as_packages() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let data = dir.path().join("data");
        let mut db = Library::open(&data)?;
        let metadata = Metadata {
            name: "示例:表?".into(),
            ..Default::default()
        };
        let resource = db.create_cheat(&metadata, None)?;
        let scope = ExportScope::Resource {
            resource: resource.clone(),
        };
        let first = export_into(&db, &scope, dir.path())?;
        assert_eq!(first.output, dir.path().join("金手指导出 · 示例_表_"));
        assert_eq!(first.exported.resources, 1);
        let second = export_into(&db, &ExportScope::Library, dir.path())?;
        assert_eq!(second.output, dir.path().join("金手指导出 · 全库"));
        let third = export_into(&db, &scope, dir.path())?;
        assert_eq!(third.output, dir.path().join("金手指导出 · 示例_表_ (2)"));
        assert!(export_into(&db, &ExportScope::Game { game: 42 }, dir.path()).is_err());

        let source = Source {
            path: Some(first.output.clone()),
            url: None,
            entry: None,
        };
        let error = load(&source).err().expect("a migration export is not a package");
        assert!(error.to_string().contains("导入迁移包"));
        let migrated = import_export_value(&data, first.output.to_str().unwrap(), true)?;
        assert_eq!(migrated["resources"][0]["id"], resource.as_str());
        assert_eq!(migrated["scope"], "resource");
        Ok(())
    }

    #[test]
    fn change_values_accept_the_js_union_shape_and_reject_unknown_kinds() -> Result<()> {
        let dir = tempfile::tempdir()?;
        change_value(
            dir.path(),
            serde_json::json!({ "kind": "new_text", "game": null, "name": "秘籍", "entries": [
                { "category": "金钱", "name": "加钱", "content": "give gold 1000", "usage": "" }
            ] }),
        )?;
        let snapshot = catalog_value(dir.path())?;
        assert_eq!(snapshot["resources"][0]["metadata"]["name"], "秘籍");
        assert_eq!(snapshot["resources"][0]["versions"][0]["data"]["entries"][0]["content"], "give gold 1000");

        change_value(
            dir.path(),
            serde_json::json!({ "kind": "trash_days", "days": 90 }),
        )?;
        assert_eq!(catalog_value(dir.path())?["trash_days"], 90);
        assert!(change_value(dir.path(), serde_json::json!({ "kind": "nope" })).is_err());
        Ok(())
    }

    #[test]
    fn prompts_values_fill_fields_and_report_items() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let value = prompts_value(
            dir.path(),
            &["find-game-cheats".into()],
            None,
            &BTreeMap::from([("gameName".to_string(), "示例".to_string())]),
        )?;
        assert_eq!(value["fields"]["gameName"], "示例");
        assert_eq!(value["report"]["items"][0]["template"], "find-game-cheats");
        assert_eq!(value["report"]["items"][0]["status"], "needs_game");
        Ok(())
    }
}
