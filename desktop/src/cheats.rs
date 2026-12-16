use super::Desktop;
use game_launcher::{
    Availability, Conflict, Library, ToolRequest, ToolStatus, agent,
    authors::FavoriteAuthor,
    catalog::{Defaults, Feature, Kind, Metadata, Scope, TextEntry, Version},
    compatibility::{Compatibility, CompatibilityMark, GameBuild},
    open_tool_while_running,
    packages::{
        self, Duplicate, EntryRequired, Package, Revision,
        migration::{self, ExportScope, Exported, Migrated},
    },
    tools::{self, CheatEngine, Timing},
    trash::TrashedCheat,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use tauri::State;

#[derive(Serialize)]
pub(super) struct Catalog {
    games: Vec<Entry>,
    resources: Vec<Item>,
    /// The player's favourite authors in their preferred order, with resource counts.
    authors: Vec<FavoriteAuthor>,
    /// Deleted resources waiting out the retention period, most recent first.
    trash: Vec<TrashedCheat>,
    /// Days a deleted resource stays in the trash; shared by every device.
    trash_days: u32,
}

#[derive(Serialize)]
struct Entry {
    id: i64,
    title: String,
    archived: bool,
    entry_id: String,
    defaults: Defaults,
    /// Pending choices for the shared default.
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
    compatibility: BTreeMap<String, Compatibility>,
    /// Trainers only.
    timing: Option<Timing>,
    /// Pending choices for this resource and the notes of its versions.
    conflicts: Vec<Conflict>,
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub(super) enum Change {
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
pub(super) struct Source {
    path: Option<PathBuf>,
    url: Option<String>,
    entry: Option<String>,
}

#[derive(Serialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub(super) enum Preview {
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
pub(super) struct Import {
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

fn load(source: &Source) -> anyhow::Result<Loaded> {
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

fn preview(library: &Library, loaded: Loaded) -> anyhow::Result<Preview> {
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

#[cfg(test)]
fn import(library: &mut Library, request: Import) -> anyhow::Result<String> {
    let loaded = load(&request.source)?;
    import_loaded(library, loaded, request)
}

fn import_loaded(library: &mut Library, loaded: Loaded, request: Import) -> anyhow::Result<String> {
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

fn catalog(library: &Library) -> anyhow::Result<Catalog> {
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
            .collect::<anyhow::Result<_>>()?;
        let compatibility = versions
            .iter()
            .map(|v| {
                let mark = match (game, &build) {
                    (Some(game), Some(build)) => {
                        library.cheat_compatibility(game, &v.id, build)?
                    }
                    _ => Compatibility::unverified(),
                };
                Ok((v.id.clone(), mark))
            })
            .collect::<anyhow::Result<_>>()?;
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

fn source_url(url: &str) -> anyhow::Result<&str> {
    let url = url.trim();
    anyhow::ensure!(
        tauri::Url::parse(url)
            .is_ok_and(|parsed| parsed.has_host() && matches!(parsed.scheme(), "https" | "http")),
        "请填写完整的 HTTP 或 HTTPS 来源链接"
    );
    Ok(url)
}

fn apply(library: &mut Library, change: Change) -> anyhow::Result<()> {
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

#[tauri::command]
pub(super) fn cheat_catalog(state: State<'_, Desktop>) -> Result<Catalog, String> {
    let mut library = state.library.lock().map_err(|e| e.to_string())?;
    // What has outlived the retention period goes before the trash is shown.
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64);
    // A resource that cannot be reclaimed stays in the trash and is tried again; the
    // library still opens.
    if let Err(error) = library.purge_expired_cheats(now) {
        log::warn!(target: "cheats", "回收站到期清理失败 · {error:#}");
    }
    catalog(&library).map_err(|e| format!("{e:#}"))
}

/// The filled prompts plus the fields they were built from, so the form shows what the launcher
/// filled and the player can correct it before copying.
#[derive(Serialize)]
pub(super) struct Prompts {
    fields: game_launcher::prompts::Fields,
    report: agent::Report,
}

/// Fills the Agent templates. Provided fields win over what the library fills; the report is the
/// same one `game-launcher cheats prompts --json` prints, so the copies match the CLI exactly.
#[tauri::command]
pub(super) fn cheat_prompts(
    state: State<'_, Desktop>,
    templates: Vec<String>,
    game: Option<i64>,
    fields: Vec<(String, String)>,
) -> Result<Prompts, String> {
    let library = state.library.lock().map_err(|e| e.to_string())?;
    let ids: Vec<&str> = templates.iter().map(String::as_str).collect();
    let (fields, report) =
        agent::draft(&library, &ids, game, &fields).map_err(|e| format!("{e:#}"))?;
    Ok(Prompts { fields, report })
}

#[tauri::command]
pub(super) fn change_cheat(state: State<'_, Desktop>, change: Change) -> Result<(), String> {
    let mut library = state.library.lock().map_err(|e| e.to_string())?;
    apply(&mut library, change).map_err(|e| format!("{e:#}"))
}

#[tauri::command]
pub(super) async fn inspect_cheat(
    state: State<'_, Desktop>,
    resource: String,
    version: String,
) -> Result<bool, String> {
    let directory = state.directory.clone();
    tauri::async_runtime::spawn_blocking(move || {
        Library::open(&directory)
            .and_then(|db| db.inspect_originals(&resource, &version))
            .map_err(|e| format!("{e:#}"))
    })
    .await
    .map_err(|e| e.to_string())?
}

/// What the player sees before confirming local trust.
#[derive(Serialize)]
pub(super) struct TrustReview {
    author: String,
    author_url: String,
    source_url: String,
    fingerprint: String,
    entry: String,
    files: Vec<String>,
    trusted: bool,
}

fn review_trust(library: &Library, resource: &str, version: &str) -> anyhow::Result<TrustReview> {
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
fn confirm_trust(library: &Library, resource: &str, version: &str, fingerprint: &str) -> anyhow::Result<()> {
    let copy = library.create_runtime_copy(resource, version)?;
    library.confirm_copy(&copy, fingerprint)?;
    copy.discard()
}

/// The result of a dry run: everything a launch would use, nothing started.
#[derive(Serialize)]
pub(super) struct ToolCheck {
    program: PathBuf,
    args: Vec<String>,
    timing: Timing,
}

fn check_tool(library: &Library, resource: &str, version: &str, clues: &tools::Clues) -> anyhow::Result<ToolCheck> {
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

async fn blocking<T: Send + 'static>(
    command: &'static str,
    state: &State<'_, Desktop>,
    operation: impl FnOnce(&Library) -> anyhow::Result<T> + Send + 'static,
) -> Result<T, String> {
    let directory = state.directory.clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        Library::open(&directory).and_then(|db| operation(&db))
    })
    .await;
    match result {
        Ok(Ok(value)) => {
            log::debug!(target: "desktop", "命令 {command} 完成");
            Ok(value)
        }
        Ok(Err(error)) => {
            let text = format!("{error:#}");
            log::error!(target: "desktop", "命令 {command} 失败 · {text}");
            Err(text)
        }
        Err(error) => {
            let text = error.to_string();
            log::error!(target: "desktop", "命令 {command} 中断 · {text}");
            Err(text)
        }
    }
}

#[tauri::command]
pub(super) async fn cheat_engine_status(state: State<'_, Desktop>) -> Result<CheatEngine, String> {
    blocking("cheat_engine_status", &state, |db| db.cheat_engine(&tools::system_clues())).await
}

/// `None` returns to automatic discovery. The path stays on this device.
#[tauri::command]
pub(super) async fn choose_cheat_engine(
    state: State<'_, Desktop>,
    path: Option<PathBuf>,
) -> Result<CheatEngine, String> {
    blocking("choose_cheat_engine", &state, move |db| {
        db.choose_cheat_engine(path.as_deref())?;
        db.cheat_engine(&tools::system_clues())
    })
    .await
}

#[tauri::command]
pub(super) fn open_cheat_engine_site() -> Result<(), String> {
    super::online_covers::open_fixed_page(tools::CE_SITE)
        .map_err(|_| "无法打开 Cheat Engine 官网".into())
}

#[tauri::command]
pub(super) async fn review_cheat_trust(
    state: State<'_, Desktop>,
    resource: String,
    version: String,
) -> Result<TrustReview, String> {
    blocking("review_cheat_trust", &state, move |db| review_trust(db, &resource, &version)).await
}

#[tauri::command]
pub(super) async fn confirm_cheat_trust(
    state: State<'_, Desktop>,
    resource: String,
    version: String,
    fingerprint: String,
) -> Result<(), String> {
    blocking("confirm_cheat_trust", &state, move |db| confirm_trust(db, &resource, &version, &fingerprint)).await
}

#[tauri::command]
pub(super) async fn revoke_cheat_trust(
    state: State<'_, Desktop>,
    fingerprint: String,
) -> Result<(), String> {
    blocking("revoke_cheat_trust", &state, move |db| db.revoke_trust(&fingerprint)).await
}

#[tauri::command]
pub(super) async fn check_cheat_tool(
    state: State<'_, Desktop>,
    resource: String,
    version: String,
) -> Result<ToolCheck, String> {
    blocking("check_cheat_tool", &state, move |db| check_tool(db, &resource, &version, &tools::system_clues())).await
}

#[tauri::command]
pub(super) async fn cheat_plan(state: State<'_, Desktop>, id: i64) -> Result<tools::CheatPlan, String> {
    blocking("cheat_plan", &state, move |db| db.cheat_plan(id)).await
}

/// Only an explicit choice by the player changes this; launches never do.
#[tauri::command]
pub(super) async fn set_cheat_preference(
    state: State<'_, Desktop>,
    id: i64,
    always: bool,
) -> Result<tools::CheatPlan, String> {
    blocking("set_cheat_preference", &state, move |db| {
        db.set_cheat_preference(id, always)?;
        db.cheat_plan(id)
    })
    .await
}

/// Open a tool for a game that is already running, from its own session worker.
#[tauri::command]
pub(super) async fn open_cheat_tool(
    state: State<'_, Desktop>,
    id: i64,
    tool: ToolRequest,
) -> Result<ToolStatus, String> {
    let cli = state.cli.clone();
    let directory = state.directory.clone();
    tauri::async_runtime::spawn_blocking(move || {
        open_tool_while_running(&cli, &directory, id, &tool).map_err(|e| format!("{e:#}"))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub(super) async fn cheat_history(
    state: State<'_, Desktop>,
    id: i64,
) -> Result<Vec<tools::CheatSession>, String> {
    blocking("cheat_history", &state, move |db| db.cheat_history(id)).await
}

#[tauri::command]
pub(super) async fn preview_cheat(
    state: State<'_, Desktop>,
    source: Source,
) -> Result<Preview, String> {
    let loaded = tauri::async_runtime::spawn_blocking(move || load(&source))
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| format!("{e:#}"))?;
    let library = state.library.lock().map_err(|e| e.to_string())?;
    preview(&library, loaded).map_err(|e| format!("{e:#}"))
}

#[tauri::command]
pub(super) async fn import_cheat(
    state: State<'_, Desktop>,
    request: Import,
) -> Result<String, String> {
    // Read and hash outside the lock; import re-reads and checks the fingerprint.
    let request = tauri::async_runtime::spawn_blocking(move || {
        load(&request.source).map(|loaded| (loaded, request))
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| format!("{e:#}"))?;
    let (loaded, request) = request;
    let mut library = state.library.lock().map_err(|e| e.to_string())?;
    import_loaded(&mut library, loaded, request).map_err(|e| format!("{e:#}"))
}

/// Windows-safe folder name for an export.
fn export_name(label: &str) -> String {
    let cleaned: String = label
        .chars()
        .map(|c| if c.is_control() || r#"<>:"/\|?*"#.contains(c) { '_' } else { c })
        .take(60)
        .collect();
    format!("金手指导出 · {}", cleaned.trim().trim_end_matches(['.', ' ']))
}

/// A new folder under `parent`, never an existing one.
fn export_target(library: &Library, scope: &ExportScope, parent: &std::path::Path) -> anyhow::Result<PathBuf> {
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
            .collect::<anyhow::Result<Vec<_>>>()?
            .into_iter()
            .flatten()
            .find(|g| g.id == *game)
            .map(|g| g.title)
            .ok_or_else(|| anyhow::anyhow!("找不到游戏 {game}"))?,
        ExportScope::Library => "全库".into(),
    };
    let base = export_name(&label);
    for n in 1..1000 {
        let name = if n == 1 { base.clone() } else { format!("{base} ({n})") };
        let path = parent.join(name);
        if !path.try_exists()? {
            return Ok(path);
        }
    }
    anyhow::bail!("导出位置已有太多同名文件夹")
}

#[derive(Serialize)]
pub(super) struct ExportDone {
    output: PathBuf,
    exported: Exported,
}

fn export_into(library: &Library, scope: &ExportScope, parent: &std::path::Path) -> anyhow::Result<ExportDone> {
    let output = export_target(library, scope, parent)?;
    let exported = library.export_cheats(scope, &output)?;
    Ok(ExportDone { output, exported })
}

/// Writes a migration export into a new folder under `folder`. Local trust stays here.
#[tauri::command]
pub(super) async fn export_cheats(
    state: State<'_, Desktop>,
    scope: ExportScope,
    folder: PathBuf,
) -> Result<ExportDone, String> {
    blocking("export_cheats", &state, move |db| export_into(db, &scope, &folder)).await
}

/// Imports a migration export, or with `write` off reports what importing would do.
#[tauri::command]
pub(super) async fn import_cheat_export(
    state: State<'_, Desktop>,
    path: PathBuf,
    write: bool,
) -> Result<Migrated, String> {
    let directory = state.directory.clone();
    tauri::async_runtime::spawn_blocking(move || {
        Library::open(&directory)
            .and_then(|mut db| db.import_cheat_export(&path, write))
            .map_err(|e| format!("{e:#}"))
    })
    .await
    .map_err(|e| e.to_string())?
}

/// The command template this device would run. Never saved by reading it.
#[tauri::command]
pub(super) fn agent_settings(state: State<'_, Desktop>) -> game_launcher::agent_run::CommandTemplate {
    game_launcher::agent_run::load_template(&state.directory)
}

/// Stores the player's command template in `agent.json`. Only the player writes it.
#[tauri::command]
pub(super) fn save_agent_settings(
    state: State<'_, Desktop>,
    command: String,
) -> Result<game_launcher::agent_run::CommandTemplate, String> {
    game_launcher::agent_run::save_command(&state.directory, &command)
        .map_err(|e| format!("{e:#}"))?;
    Ok(game_launcher::agent_run::load_template(&state.directory))
}

/// Agent CLIs found on this device, offered as suggestions. Never chosen or run here.
#[tauri::command]
pub(super) async fn detect_agents() -> Result<Vec<game_launcher::agent_run::Suggestion>, String> {
    tauri::async_runtime::spawn_blocking(game_launcher::agent_run::detect)
        .await
        .map_err(|e| e.to_string())
}

/// Fills the prompt and shows the command line for one game, without starting anything.
#[tauri::command]
pub(super) fn agent_prepare(
    state: State<'_, Desktop>,
    game: i64,
) -> Result<agent::session::View, String> {
    Ok(agent::session::prepare(&state.directory, game))
}

/// What the run is doing now, including the log tail while it runs and the summary after.
#[tauri::command]
pub(super) fn agent_view() -> agent::session::View {
    agent::session::view()
}

/// Starts the prepared run in the background. The page polls `agent_view` for the end.
#[tauri::command]
pub(super) fn agent_start() -> agent::session::View {
    agent::session::start()
}

/// Ends the run's whole process tree, or gives up a preparation.
#[tauri::command]
pub(super) fn agent_cancel() -> agent::session::View {
    agent::session::cancel();
    agent::session::view()
}

/// Forgets a finished run and removes its directory.
#[tauri::command]
pub(super) fn agent_discard() -> agent::session::View {
    agent::session::discard();
    agent::session::view()
}

/// Opens a run's directory in Explorer. The page passes the directory it was shown, so nothing is
/// opened that the player was not already told about.
#[tauri::command]
pub(super) fn agent_open(directory: Option<PathBuf>) -> Result<(), String> {
    match directory {
        Some(directory) => super::logs::reveal(&directory),
        None => Err("还没有运行目录".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use game_launcher::{
        Installation,
        catalog::{Kind, VersionData},
        compatibility::{CompatibilityMark, CompatibilityReason, CompatibilityState},
    };

    #[test]
    fn catalog_preserves_history_and_choices_and_rejects_invalid_source_changes()
    -> anyhow::Result<()> {
        let dir = tempfile::tempdir()?;
        let mut db = Library::open(dir.path())?;
        let game = db
            .add(
                "游戏".into(),
                Installation {
                    executable: std::env::current_exe()?,
                    args: vec![],
                    working_directory: None,
                    save_directory: None,
                },
                None,
            )?
            .id;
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
    fn catalog_reports_the_same_compatibility_as_the_library_and_can_mark_versions()
    -> anyhow::Result<()> {
        let dir = tempfile::tempdir()?;
        let exe = dir.path().join("Game.exe");
        std::fs::write(&exe, "one")?;
        let mut db = Library::open(dir.path())?;
        let game = db
            .add(
                "游戏".into(),
                Installation {
                    executable: exe.clone(),
                    args: vec![],
                    working_directory: None,
                    save_directory: None,
                },
                None,
            )?
            .id;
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

        let snapshot = catalog(&db)?;
        let item = &snapshot.resources[0];
        let build = item.build.as_ref().expect("a game with resources has a build");
        assert_eq!(build.unreadable, None);
        assert_eq!(item.compatibility[&version].state, CompatibilityState::Verified);

        // The same reported version, different file content: the catalog asks for review.
        std::fs::write(&exe, "two")?;
        let snapshot = catalog(&db)?;
        let item = &snapshot.resources[0];
        assert_eq!(item.compatibility[&version].state, CompatibilityState::Stale);
        assert_eq!(
            item.compatibility[&version].reason,
            Some(CompatibilityReason::GameFileChanged)
        );

        apply(
            &mut db,
            Change::Compatibility {
                game,
                version: version.clone(),
                state: None,
            },
        )?;
        assert_eq!(
            catalog(&db)?.resources[0].compatibility[&version].state,
            CompatibilityState::Unverified
        );
        Ok(())
    }

    #[test]
    fn checking_a_version_distinguishes_missing_originals_from_trusted_content()
    -> anyhow::Result<()> {
        let dir = tempfile::tempdir()?;
        let mut db = Library::open(dir.path())?;
        let path = dir.path().join("fixture.ct");
        std::fs::write(&path, "fixture")?;
        let resource = db.import_package(&packages::validate_package(&path, None)?)?;
        let mut version = db.cheat_versions(&resource)?.remove(0);
        assert!(!db.inspect_originals(&resource, &version.id)?);
        let copy = db.create_runtime_copy(&resource, &version.id)?;
        db.confirm_copy(&copy, &db.review_copy(&copy)?.fingerprint)?;
        assert!(db.inspect_originals(&resource, &version.id)?);
        version.data.files[0].object_id = "missing".into();
        let broken = db.append_cheat_version(&resource, Kind::Ct, &version.data)?;
        assert!(db.inspect_originals(&resource, &broken).is_err());
        Ok(())
    }

    #[test]
    fn cancelled_or_stale_previews_leave_the_library_unchanged() -> anyhow::Result<()> {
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
    fn text_cheats_are_created_and_edited_without_touching_the_parent() -> anyhow::Result<()> {
        use game_launcher::catalog::TextEntry;
        let dir = tempfile::tempdir()?;
        let mut db = Library::open(dir.path())?;
        let entries = vec![TextEntry {
            category: "金钱".into(),
            name: "加钱".into(),
            content: "give gold 1000\n二行".into(),
            usage: "按 ~ 打开控制台".into(),
        }];
        apply(
            &mut db,
            Change::NewText {
                game: None,
                name: "秘籍".into(),
                entries: entries.clone(),
            },
        )?;
        let item = catalog(&db)?.resources.remove(0);
        let parent = item.versions[0].id.clone();
        let mut edited = entries.clone();
        edited[0].content.push_str("\n三行");
        apply(
            &mut db,
            Change::EditText {
                resource: item.id.clone(),
                parent: parent.clone(),
                entries: edited.clone(),
            },
        )?;
        let versions = catalog(&db)?.resources.remove(0).versions;
        assert_eq!(versions[0].data.text_entries, entries);
        assert_eq!(versions[1].data.text_entries, edited);
        assert_eq!(versions[1].data.parent_id, Some(parent));
        Ok(())
    }

    #[test]
    fn notes_deletion_and_choices_reach_the_library_and_the_catalog() -> anyhow::Result<()> {
        use game_launcher::catalog::Feature;
        let dir = tempfile::tempdir()?;
        let mut db = Library::open(dir.path())?;
        let resource = db.create_cheat(&Metadata { name: "表".into(), ..Default::default() }, None)?;
        let feature = Feature {
            original: "Infinite HP".into(),
            zh: "无限生命".into(),
            hotkey: "F1".into(),
            note: String::new(),
            source: String::new(),
        };
        let version = db.append_cheat_version(
            &resource,
            Kind::Link,
            &VersionData { features: vec![feature.clone()], ..Default::default() },
        )?;
        apply(
            &mut db,
            Change::Notes {
                version: version.clone(),
                instructions: "先读档".into(),
                features: vec![Feature { hotkey: "Ctrl+F1".into(), ..feature }],
            },
        )?;
        let snapshot = catalog(&db)?;
        let data = &snapshot.resources[0].versions[0].data;
        assert_eq!((data.instructions.as_str(), data.features[0].hotkey.as_str()), ("先读档", "Ctrl+F1"));
        assert!(snapshot.resources[0].conflicts.is_empty());
        let unknown = Change::Resolve {
            record: format!("resource/{resource}"),
            path: "/metadata/name".into(),
            choice: 0,
        };
        assert!(apply(&mut db, unknown).is_err(), "nothing is pending");

        apply(&mut db, Change::Delete { resource })?;
        assert!(catalog(&db)?.resources.is_empty());
        Ok(())
    }

    #[test]
    fn the_trash_lists_restores_purges_and_keeps_its_period() -> anyhow::Result<()> {
        let dir = tempfile::tempdir()?;
        let mut db = Library::open(dir.path())?;
        let metadata = |name: &str| Metadata { name: name.into(), ..Default::default() };
        let kept = db.create_cheat(&metadata("留下"), None)?;
        let gone = db.create_cheat(&metadata("彻底删除"), None)?;
        apply(&mut db, Change::Delete { resource: kept.clone() })?;
        apply(&mut db, Change::Delete { resource: gone.clone() })?;
        let snapshot = catalog(&db)?;
        assert!(snapshot.resources.is_empty());
        assert_eq!(snapshot.trash_days, 30);
        assert_eq!(snapshot.trash.len(), 2);

        apply(&mut db, Change::Restore { resource: kept.clone() })?;
        apply(&mut db, Change::Purge { resource: gone.clone() })?;
        assert!(apply(&mut db, Change::Purge { resource: kept.clone() }).is_err(), "not in the trash");
        assert!(apply(&mut db, Change::TrashDays { days: 0 }).is_err());
        apply(&mut db, Change::TrashDays { days: 90 })?;
        let snapshot = catalog(&db)?;
        assert_eq!(snapshot.resources.iter().map(|r| r.id.as_str()).collect::<Vec<_>>(), [kept.as_str()]);
        assert!(snapshot.trash.is_empty());
        assert_eq!(snapshot.trash_days, 90);
        Ok(())
    }

    #[test]
    fn exports_go_to_new_named_folders_and_are_not_previewed_as_packages() -> anyhow::Result<()> {
        let dir = tempfile::tempdir()?;
        let mut db = Library::open(&dir.path().join("data"))?;
        let metadata = Metadata { name: "示例:表?".into(), ..Default::default() };
        let resource = db.create_cheat(&metadata, None)?;
        let scope = ExportScope::Resource { resource: resource.clone() };
        let first = export_into(&db, &scope, dir.path())?;
        assert_eq!(first.output, dir.path().join("金手指导出 · 示例_表_"));
        assert_eq!(first.exported.resources, 1);
        let second = export_into(&db, &ExportScope::Library, dir.path())?;
        assert_eq!(second.output, dir.path().join("金手指导出 · 全库"));
        let third = export_into(&db, &scope, dir.path())?;
        assert_eq!(third.output, dir.path().join("金手指导出 · 示例_表_ (2)"));
        assert!(export_into(&db, &ExportScope::Game { game: 42 }, dir.path()).is_err());

        let source = Source { path: Some(first.output.clone()), url: None, entry: None };
        let error = load(&source).err().expect("a migration export is not a package");
        assert!(error.to_string().contains("导入迁移包"));
        let mut clean = Library::open(&dir.path().join("clean"))?;
        let migrated = clean.import_cheat_export(&first.output, true)?;
        assert_eq!(migrated.resources[0].id, resource);
        Ok(())
    }
}
