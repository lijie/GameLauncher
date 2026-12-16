//! The `cheats` command contract for external Agents. Every command builds one report; nothing
//! here can grant trust, run a file, delete a resource or change a default.
use crate::Library;
use crate::agent_run::{self, Located};
use crate::authors::{self, FavoriteAuthor};
use crate::catalog::{Defaults, Kind, Resource, SourceStatus, Version};
use crate::compatibility::{Compatibility, CompatibilityState, GameBuild};
use crate::packages::migration::{self, ExportScope, Migrated};
use crate::packages::{self, EntryRequired, Package, UnsupportedSchema};
use crate::prompts::{self, Fields, Template};
use anyhow::Result;
use serde::Serialize;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

pub mod session;

pub const SCHEMA_VERSION: u32 = 1;

/// One JSON object on stdout. Items and errors are reported per entry.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    pub schema_version: u32,
    pub items: Vec<Value>,
    pub errors: Vec<Problem>,
}

#[derive(Debug, Serialize)]
pub struct Problem {
    pub code: &'static str,
    pub message: String,
    /// The manifest path or ID the error belongs to. Null when it concerns the whole command.
    pub item: Value,
}

impl Default for Report {
    fn default() -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            items: Vec::new(),
            errors: Vec::new(),
        }
    }
}

impl Report {
    pub fn failed(&self) -> bool {
        !self.errors.is_empty()
    }

    pub(crate) fn fail(
        &mut self,
        code: &'static str,
        message: impl Into<String>,
        item: impl Into<Value>,
    ) {
        self.errors.push(Problem {
            code,
            message: message.into(),
            item: item.into(),
        });
    }

    /// A failure with a stable code, reported as the command's one item.
    pub(crate) fn coded(&mut self, code: &'static str, message: impl Into<String>) {
        self.fail(code, message, Value::Null);
    }

    /// A failure of the whole command, such as an unreadable or busy library.
    pub fn failure(error: &anyhow::Error) -> Self {
        let mut report = Self::default();
        let code = match code(error) {
            "invalid_package" => "library_error",
            code => code,
        };
        report.fail(code, format!("{error:#}"), Value::Null);
        report
    }
}

/// An error with a stable code, for failures found before the library is asked.
#[derive(Debug)]
struct Coded(&'static str, String);

impl std::fmt::Display for Coded {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.1)
    }
}

impl std::error::Error for Coded {}

fn code(error: &anyhow::Error) -> &'static str {
    for cause in error.chain() {
        if let Some(Coded(code, _)) = cause.downcast_ref() {
            return code;
        }
        if cause.is::<UnsupportedSchema>() {
            return "unsupported_schema_version";
        }
        if cause.is::<EntryRequired>() {
            return "entry_required";
        }
        if cause.is::<serde_json::Error>() {
            return "invalid_manifest";
        }
        if cause
            .downcast_ref::<std::io::Error>()
            .is_some_and(|e| e.kind() == std::io::ErrorKind::NotFound)
        {
            return "not_found";
        }
    }
    "invalid_package"
}

fn coded(code: &'static str, message: impl Into<String>) -> anyhow::Error {
    Coded(code, message.into()).into()
}

struct GameRow {
    id: i64,
    title: String,
    archived: bool,
    entry_id: String,
}

impl GameRow {
    fn json(&self) -> Value {
        json!({ "id": self.id, "title": self.title, "archived": self.archived })
    }
}

struct Catalog {
    games: Vec<GameRow>,
    resources: Vec<Resource>,
    conflicts: Vec<crate::Conflict>,
    /// The executable build each game with resources reports on this device. Read once, so a
    /// command never hashes the same executable twice.
    builds: BTreeMap<i64, GameBuild>,
    /// The player's favourite authors, in their preferred order. Only ordering and prompt text.
    authors: Vec<FavoriteAuthor>,
}

impl Catalog {
    fn load(library: &Library) -> Result<Self> {
        let mut games = Vec::new();
        for archived in [false, true] {
            for game in library.browse(archived, false)? {
                games.push(GameRow {
                    entry_id: library.shared_entry_id(game.id)?,
                    id: game.id,
                    title: game.title,
                    archived,
                });
            }
        }
        let mut resources = library.cheat_resources()?;
        let authors = library.favorite_authors()?;
        // Favourite authors come first, in the player's order; everything else keeps its order.
        resources.sort_by_key(|resource| {
            authors::rank(&authors, &resource.metadata).unwrap_or(usize::MAX)
        });
        let needed = resources
            .iter()
            .filter_map(|resource| resource.entry_id.as_ref())
            .filter_map(|entry| games.iter().find(|game| &game.entry_id == entry))
            .map(|game| game.id);
        let builds = library.game_builds(needed)?;
        Ok(Self {
            games,
            resources,
            conflicts: library.cheat_conflicts()?,
            builds,
            authors,
        })
    }

    fn game(&self, entry: Option<&str>) -> Option<&GameRow> {
        entry.and_then(|entry| self.games.iter().find(|g| g.entry_id == entry))
    }

    fn resource(&self, id: &str) -> Option<&Resource> {
        self.resources.iter().find(|r| r.id == id)
    }
}

/// A resource with its versions, as the list and info commands show it.
struct View<'a> {
    resource: &'a Resource,
    game: Option<&'a GameRow>,
    build: Option<&'a GameBuild>,
    versions: Vec<Version>,
    defaults: Defaults,
}

impl<'a> View<'a> {
    fn new(library: &Library, catalog: &'a Catalog, resource: &'a Resource) -> Result<Self> {
        let game = catalog.game(resource.entry_id.as_deref());
        Ok(Self {
            resource,
            game,
            build: game.and_then(|game| catalog.builds.get(&game.id)),
            versions: library.cheat_versions(&resource.id)?,
            defaults: match game {
                Some(game) => library.cheat_defaults(game.id)?,
                None => Defaults::default(),
            },
        })
    }

    /// The player's mark against the current game build, or "unverified" when there is no game
    /// to compare with.
    fn compatibility(&self, library: &Library, version: &str) -> Result<Compatibility> {
        match (self.game, self.build) {
            (Some(game), Some(build)) => library.cheat_compatibility(game.id, version, build),
            _ => Ok(Compatibility::unverified()),
        }
    }

    /// The default version when it belongs to this resource, otherwise the latest.
    fn current(&self) -> Option<&Version> {
        self.defaults
            .effective()
            .and_then(|id| self.versions.iter().find(|v| v.id == id))
            .or(self.versions.last())
    }

    fn default_index(&self) -> Option<usize> {
        let id = self.defaults.effective()?;
        self.versions.iter().position(|v| v.id == id)
    }

    fn version(&self, library: &Library, v: &Version, detailed: bool) -> Result<Value> {
        let d = &v.data;
        let compatibility = self.compatibility(library, &v.id)?;
        let mut value = json!({
            "versionId": v.id,
            "release": d.release,
            "gameVersion": d.game_version,
            "channel": d.channel,
            "availability": library.cheat_availability(&v.id)?,
            // Only the player's mark and the observed game build decide this.
            "compatibility": compatibility.state,
            "compatibilityReason": compatibility.reason,
            "verifiedAt": compatibility.verified_unix_ms,
            "verifiedGameVersion": compatibility.verified_game_version,
            "personal": d.personal,
            "parentId": d.parent_id,
            "entry": d.entry_path,
            "files": d.files.len(),
            "features": d.features.len(),
            "sharedDefault": self.defaults.shared.as_deref() == Some(&v.id),
            "localDefault": self.defaults.local.as_deref() == Some(&v.id),
        });
        if detailed {
            value["files"] = json!(d.files.iter().map(|f| &f.path).collect::<Vec<_>>());
            value["features"] = json!(d.features);
            value["instructions"] = json!(d.instructions);
            value["evidence"] = json!(d.evidence);
            value["entries"] = json!(d.text_entries);
            value["gameName"] = json!(d.game_name);
            value["readme"] = json!(d.readme.is_some());
        }
        Ok(value)
    }

    fn summary(&self) -> Value {
        let m = &self.resource.metadata;
        json!({
            "resourceId": self.resource.id,
            "name": m.name,
            "type": m.kind,
            "game": self.game.map(GameRow::json),
            "currentVersionId": self.current().map(|v| &v.id),
        })
    }

    fn json(&self, library: &Library, catalog: &Catalog, detailed: bool) -> Result<Value> {
        let m = &self.resource.metadata;
        let mut value = self.summary();
        let records: Vec<String> = std::iter::once(format!("resource/{}", self.resource.id))
            .chain(self.versions.iter().map(|v| format!("note/{}", v.id)))
            .collect();
        let pending: Vec<_> = catalog
            .conflicts
            .iter()
            .filter(|c| records.contains(&c.record))
            .collect();
        value["author"] = json!(m.author);
        value["authorUrl"] = json!(m.author_url);
        value["favoriteAuthor"] = json!(catalog.authors.iter().any(|a| a.matches(m)));
        value["sourceUrl"] = json!(m.source_url);
        value["sourceStatus"] = json!(m.source_status);
        // The executable read for this device, or why it could not be read.
        value["gameBuild"] = json!(self.build);
        value["tags"] = json!(m.tags);
        value["pendingChoices"] = if detailed {
            json!(pending)
        } else {
            json!(pending.len())
        };
        if detailed {
            value["originalName"] = json!(m.original_name);
            value["notes"] = json!(m.notes);
        }
        value["versions"] = self
            .versions
            .iter()
            .map(|v| self.version(library, v, detailed))
            .collect::<Result<_>>()?;
        Ok(value)
    }
}

pub fn list(library: &Library) -> Result<Report> {
    let catalog = Catalog::load(library)?;
    let mut report = Report::default();
    for resource in &catalog.resources {
        report
            .items
            .push(View::new(library, &catalog, resource)?.json(library, &catalog, false)?);
    }
    Ok(report)
}

pub fn info(library: &Library, id: &str) -> Result<Report> {
    let catalog = Catalog::load(library)?;
    let mut report = Report::default();
    match catalog.resource(id) {
        Some(resource) => report
            .items
            .push(View::new(library, &catalog, resource)?.json(library, &catalog, true)?),
        None => report.fail("resource_not_found", "找不到资源", id),
    }
    Ok(report)
}

/// Games without any resource ("uncollected"), and resources lacking files or fields.
pub fn missing(library: &Library) -> Result<Report> {
    let catalog = Catalog::load(library)?;
    let mut report = Report::default();
    for game in catalog.games.iter().filter(|g| !g.archived) {
        if !catalog
            .resources
            .iter()
            .any(|r| r.entry_id.as_deref() == Some(&game.entry_id))
        {
            report
                .items
                .push(json!({ "reasons": ["uncollected"], "game": game.json() }));
        }
    }
    for resource in &catalog.resources {
        let view = View::new(library, &catalog, resource)?;
        let m = &resource.metadata;
        let mut reasons = Vec::new();
        let current = view.current();
        let availability = current
            .map(|v| library.cheat_availability(&v.id))
            .transpose()?;
        if !view
            .versions
            .iter()
            .any(|v| !v.data.files.is_empty() || !v.data.text_entries.is_empty())
        {
            reasons.push("missing_files");
        } else if availability.is_some_and(|a| a != crate::Availability::Complete) {
            reasons.push("not_downloaded");
        }
        let mut fields = Vec::new();
        if resource.entry_id.is_none() {
            fields.push("game");
        }
        if m.author.trim().is_empty() {
            fields.push("author");
        }
        if m.source_url.trim().is_empty() {
            fields.push("sourceUrl");
        }
        if current.is_some_and(|v| v.data.release.trim().is_empty()) {
            fields.push("release");
        }
        if !fields.is_empty() {
            reasons.push("missing_fields");
        }
        if !reasons.is_empty() {
            let mut item = view.summary();
            item["reasons"] = json!(reasons);
            item["missingFields"] = json!(fields);
            item["availability"] = json!(availability);
            report.items.push(item);
        }
    }
    Ok(report)
}

/// Resources whose source failed, whose game changed under the chosen version, or with candidate
/// versions newer than the chosen default.
pub fn outdated(library: &Library) -> Result<Report> {
    let catalog = Catalog::load(library)?;
    let mut report = Report::default();
    for resource in &catalog.resources {
        let view = View::new(library, &catalog, resource)?;
        let mut reasons = Vec::new();
        match resource.metadata.source_status {
            SourceStatus::Dead => reasons.push("source_dead"),
            SourceStatus::Unreachable => reasons.push("source_unreachable"),
            _ => {}
        }
        let current_compatibility = match view.current() {
            Some(version) => view.compatibility(library, &version.id)?,
            None => Compatibility::unverified(),
        };
        match current_compatibility.state {
            CompatibilityState::Stale => reasons.push("game_changed"),
            CompatibilityState::Invalid => reasons.push("marked_invalid"),
            _ => {}
        }
        let candidates: Vec<&str> = view
            .default_index()
            .map(|i| {
                view.versions[i + 1..]
                    .iter()
                    .filter(|v| !v.data.personal)
                    .map(|v| v.id.as_str())
                    .collect()
            })
            .unwrap_or_default();
        if !candidates.is_empty() {
            reasons.push("newer_candidate");
        }
        if !reasons.is_empty() {
            let mut item = view.summary();
            item["reasons"] = json!(reasons);
            item["sourceStatus"] = json!(resource.metadata.source_status);
            item["candidates"] = json!(candidates);
            item["currentCompatibility"] = json!(current_compatibility);
            if !candidates.is_empty() {
                let details = view
                    .versions
                    .iter()
                    .filter(|v| candidates.contains(&v.id.as_str()))
                    .map(|v| {
                        let d = &v.data;
                        Ok(json!({
                            "versionId": v.id,
                            "release": d.release,
                            "gameVersion": d.game_version,
                            "channel": d.channel,
                            "evidence": d.evidence,
                            "features": d.features.len() + d.text_entries.len(),
                            "files": d.files.len(),
                            "availability": library.cheat_availability(&v.id)?,
                            "compatibility": view.compatibility(library, &v.id)?.state,
                        }))
                    })
                    .collect::<Result<Vec<_>>>()?;
                item["candidateDetails"] = json!(details);
            }
            report.items.push(item);
        }
    }
    Ok(report)
}

/// Reads a package from a manifest.json, a directory holding one, or a ZIP. Never runs anything.
fn load(path: &Path) -> Result<Package> {
    if !path.try_exists()? {
        return Err(coded("not_found", "找不到清单"));
    }
    let named = |name: &str| {
        path.file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.eq_ignore_ascii_case(name))
    };
    let zip = path
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("zip"));
    let manifest = if path.is_dir() {
        path.join("manifest.json").is_file()
    } else {
        named("manifest.json") || zip
    };
    if !manifest {
        return Err(coded(
            "missing_manifest",
            "请提供 manifest.json、包含它的资源包目录或 ZIP",
        ));
    }
    packages::validate_package(path, None)
}

fn shown(path: &Path) -> String {
    path.display().to_string()
}

fn package_item(path: &Path, package: &Package) -> Value {
    json!({
        "item": shown(path),
        "name": package.metadata().name,
        "type": package.metadata().kind,
        "fingerprint": package.fingerprint(),
    })
}

/// Checks the target IDs, and refuses to guess a game from its name alone.
fn target(catalog: &Catalog, package: &Package) -> Result<Option<Vec<Value>>> {
    let (game, resource) = package.target();
    if let Some(game) = game
        && !catalog.games.iter().any(|g| g.id == game)
    {
        return Err(coded("game_not_found", format!("找不到游戏 {game}")));
    }
    if let Some(resource) = resource {
        if catalog.resource(resource).is_none() {
            return Err(coded("resource_not_found", "找不到资源"));
        }
        return Ok(None);
    }
    let hint = package.version().game_name.trim().to_lowercase();
    if game.is_some() || hint.is_empty() {
        return Ok(None);
    }
    let matches: Vec<Value> = catalog
        .games
        .iter()
        .filter(|g| g.title.trim().to_lowercase() == hint)
        .map(GameRow::json)
        .collect();
    Ok((!matches.is_empty()).then_some(matches))
}

/// Finds the package an Agent left in its run directory and reports it as `cheats validate` would,
/// with the package it validated. Nothing is imported. No package, or more than one, is an error
/// saying where one was expected and what was found instead.
pub fn validate_run(library: &mut Library, run_dir: &Path) -> Result<(Option<PathBuf>, Report)> {
    let (manifest, report) = locate_run_manifest(run_dir);
    match manifest {
        Some(path) => {
            let validation = import(library, std::slice::from_ref(&path), false)?;
            Ok((Some(path), validation))
        }
        None => Ok((None, report)),
    }
}

/// Where the package is, or an error report saying why there is none. Kept apart from validation
/// so a caller holding no library connection can say what is wrong with a run directory.
pub fn locate_run_manifest(run_dir: &Path) -> (Option<PathBuf>, Report) {
    /// Enough of a stray tree to say what the Agent did instead, without burying the summary.
    const SHOWN: usize = 20;
    let mut report = Report::default();
    match agent_run::locate_manifest(run_dir) {
        Located::Found(manifest) => return (Some(manifest), report),
        Located::Unreadable { expected, reason } => {
            report.fail(
                "unreadable_run_dir",
                format!(
                    "运行目录无法读取，资源包预期在 {}：{reason}",
                    expected.display()
                ),
                expected.display().to_string(),
            );
        }
        Located::NoManifest { expected, seen } => {
            // The scan stops two levels down and skips the launcher's own files, so say only
            // what it actually looked at.
            let found = if seen.is_empty() {
                "运行目录两层以内没有 Agent 留下的文件".to_owned()
            } else {
                let listed: Vec<String> = seen
                    .iter()
                    .take(SHOWN)
                    .map(|p| p.display().to_string())
                    .collect();
                let more = match seen.len() {
                    len if len > SHOWN => format!("，另有 {} 项未列出", len - SHOWN),
                    _ => String::new(),
                };
                format!("运行目录两层以内只有：{}{more}", listed.join("、"))
            };
            report.fail(
                "no_manifest",
                format!(
                    "没有找到资源包：预期在 {}，运行目录两层以内也没有 manifest.json。{found}",
                    expected.display()
                ),
                expected.display().to_string(),
            );
        }
        Located::Ambiguous {
            expected,
            candidates,
        } => {
            let listed: Vec<String> = candidates.iter().map(|p| p.display().to_string()).collect();
            report.fail(
                "ambiguous_manifest",
                format!(
                    "找到 {} 个资源包，无法确定是哪一个：预期只在 {}，实际有 {}",
                    listed.len(),
                    expected.display(),
                    listed.join("、")
                ),
                // A path, like every other `item`, so one shape renders everywhere.
                expected.display().to_string(),
            );
        }
    }
    (None, report)
}

/// Imports each manifest atomically, or with `write` off only reports what would happen.
/// Statuses: `new`, `candidate` (appended, defaults unchanged), `duplicate` (already there) and
/// `needs_match` (a same-named game exists; set gameId, or remove game to keep it unlinked).
pub fn import(library: &mut Library, paths: &[PathBuf], write: bool) -> Result<Report> {
    let mut report = Report::default();
    // Loaded once: resources imported by earlier items take their game from the manifest.
    let catalog = Catalog::load(library)?;
    for path in paths {
        if path.is_dir() && migration::is_cheat_export(path) {
            match library.import_cheat_export(path, write) {
                Ok(migrated) => report.items.extend(migrated_items(path, &migrated)),
                Err(error) => {
                    let code = match code(&error) {
                        "invalid_package" => "rejected",
                        code => code,
                    };
                    report.fail(code, format!("{error:#}"), shown(path))
                }
            }
            continue;
        }
        let outcome = load(path).and_then(|package| {
            let mut item = package_item(path, &package);
            if let Some(matches) = target(&catalog, &package)? {
                item["status"] = json!("needs_match");
                item["matches"] = json!(matches);
                return Ok(item);
            }
            // Read before importing, so nothing can fail after the commit.
            let similar: Vec<Value> = library
                .package_duplicates(&package)?
                .into_iter()
                .map(|d| {
                    json!({
                        "resourceId": d.resource_id,
                        "versionId": d.version_id,
                        "name": d.name,
                        "sameContent": d.identical,
                        "sharedFiles": d.shared_files,
                        "sameSource": d.same_source,
                    })
                })
                .collect();
            let imported = if write {
                library.import_cheat(&package)
            } else {
                library.check_import(&package)
            }
            .map_err(|e| coded("rejected", format!("{e:#}")))?;
            let status = if imported.created_resource {
                "new"
            } else if imported.added_version {
                "candidate"
            } else {
                "duplicate"
            };
            // A check rolls back, so new IDs would not exist.
            let real = write || !imported.created_resource;
            item["status"] = json!(status);
            item["resourceId"] = json!(real.then_some(&imported.resource_id));
            item["versionId"] = json!(
                (write || !imported.added_version)
                    .then_some(imported.version_id)
                    .flatten()
            );
            let game = catalog.game(
                catalog
                    .resource(&imported.resource_id)
                    .and_then(|r| r.entry_id.as_deref()),
            );
            item["game"] = match (game, package.target().0) {
                (Some(game), _) => game.json(),
                (None, Some(id)) => catalog
                    .games
                    .iter()
                    .find(|g| g.id == id)
                    .map_or(Value::Null, GameRow::json),
                _ => Value::Null,
            };
            if status == "new" {
                item["similar"] = json!(similar);
            }
            Ok(item)
        });
        match outcome {
            Ok(item) => report.items.push(item),
            Err(error) => report.fail(code(&error), format!("{error:#}"), shown(path)),
        }
    }
    Ok(report)
}

/// One item per resource (`new`, `merged`, `duplicate` or `deleted`, which is not brought back)
/// and per game entry the export needed (`game_created` or `game_found`).
fn migrated_items(path: &Path, migrated: &Migrated) -> Vec<Value> {
    let resources = migrated.resources.iter().map(|r| {
        json!({
            "item": shown(path),
            "status": r.status,
            "resourceId": r.id,
            "name": r.name,
            "addedVersions": r.added_versions,
        })
    });
    let games = migrated.games.iter().map(|g| {
        json!({
            "item": shown(path),
            "status": if g.created { "game_created" } else { "game_found" },
            "game": { "id": g.game_id, "title": g.title },
            "sameTitle": g.same_title,
        })
    });
    resources.chain(games).collect()
}

/// Writes a migration export of one resource with its history, one game or the whole library.
pub fn export_migration(library: &Library, scope: &ExportScope, output: &Path) -> Result<Report> {
    let mut report = Report::default();
    let catalog = Catalog::load(library)?;
    match scope {
        ExportScope::Resource { resource } if catalog.resource(resource).is_none() => {
            report.fail("resource_not_found", "找不到资源", resource.as_str());
            return Ok(report);
        }
        ExportScope::Game { game } if !catalog.games.iter().any(|g| g.id == *game) => {
            report.fail("game_not_found", format!("找不到游戏 {game}"), *game);
            return Ok(report);
        }
        _ => {}
    }
    let output = std::path::absolute(output)?;
    if output.try_exists()? {
        report.fail("output_exists", "导出目标已存在", shown(&output));
        return Ok(report);
    }
    match library.export_cheats(scope, &output) {
        Ok(exported) => report.items.push(json!({
            "status": "exported",
            "output": shown(&output),
            "games": exported.games,
            "resources": exported.resources,
            "versions": exported.versions,
            "files": exported.files,
            "authors": exported.authors,
        })),
        Err(error) => report.fail("export_failed", format!("{error:#}"), Value::Null),
    }
    Ok(report)
}

/// Statuses: `updated` (resource fields or version notes), `candidate` and `duplicate`.
pub fn update(library: &mut Library, id: &str, path: &Path) -> Result<Report> {
    let mut report = Report::default();
    if Catalog::load(library)?.resource(id).is_none() {
        report.fail("resource_not_found", "找不到资源", id);
        return Ok(report);
    }
    let outcome = load(path).and_then(|package| {
        let mut item = package_item(path, &package);
        let updated = library
            .update_cheat(id, &package)
            .map_err(|e| coded("rejected", format!("{e:#}")))?;
        item["status"] = json!(if updated.added_version {
            "candidate"
        } else if updated.changes.is_empty() {
            "duplicate"
        } else {
            "updated"
        });
        item["resourceId"] = json!(id);
        item["versionId"] = json!(updated.version_id);
        item["changes"] = json!(updated.changes);
        item["ignored"] = json!(updated.ignored);
        Ok(item)
    });
    match outcome {
        Ok(item) => report.items.push(item),
        Err(error) => report.fail(code(&error), format!("{error:#}"), shown(path)),
    }
    Ok(report)
}

/// Writes a portable package of one version: the default, or the latest when none is set.
pub fn export(library: &Library, id: &str, version: Option<&str>, output: &Path) -> Result<Report> {
    let catalog = Catalog::load(library)?;
    let mut report = Report::default();
    let Some(resource) = catalog.resource(id) else {
        report.fail("resource_not_found", "找不到资源", id);
        return Ok(report);
    };
    let view = View::new(library, &catalog, resource)?;
    let chosen = match version {
        Some(version) => match view.versions.iter().find(|v| v.id == version) {
            Some(v) => Some(v.id.clone()),
            None => {
                report.fail("version_not_found", "找不到版本", version);
                return Ok(report);
            }
        },
        None => view.current().map(|v| v.id.clone()),
    };
    if chosen.is_none() && resource.metadata.kind != Kind::Link {
        report.fail("version_not_found", "资源没有版本", id);
        return Ok(report);
    }
    let output = std::path::absolute(output)?;
    if output.try_exists()? {
        report.fail("output_exists", "导出目标已存在", shown(&output));
        return Ok(report);
    }
    match library.export_package(id, chosen.as_deref(), &output) {
        Ok(()) => report.items.push(json!({
            "status": "exported",
            "resourceId": id,
            "versionId": chosen,
            "output": shown(&output),
        })),
        Err(error) => report.fail("export_failed", format!("{error:#}"), id),
    }
    Ok(report)
}

/// One readable line per item for the non-JSON form.
pub fn line(item: &Value) -> String {
    let mut parts = Vec::new();
    for key in ["status", "reasons", "resourceId", "versionId", "type", "name", "item", "output"] {
        match &item[key] {
            Value::Null => {}
            Value::String(text) => parts.push(text.clone()),
            other => parts.push(other.to_string()),
        }
    }
    if let Some(title) = item["game"]["title"].as_str() {
        parts.push(format!("《{title}》#{}", item["game"]["id"]));
    }
    parts.join("  ")
}

/// The one summary line for a run item: how it ended, the exit code, how long it took and where
/// the log is. `None` for any other kind of item.
pub fn run_line(item: &Value) -> Option<String> {
    let log = item["logPath"].as_str()?;
    let status = item["status"].as_str().unwrap_or_default();
    let game = match (item["game"]["title"].as_str(), item["game"]["id"].as_i64()) {
        (Some(title), Some(id)) => format!("《{title}》#{id}"),
        _ => String::new(),
    };
    let code = match &item["exitCode"] {
        Value::Null => "无返回码".to_owned(),
        code => format!("返回码 {code}"),
    };
    let secs = item["durationMs"].as_u64().unwrap_or(0) as f64 / 1000.0;
    let line = format!("{status}  {game}  {code}  {secs:.1} 秒  日志 {log}");
    Some(line.trim_start().to_owned())
}

/// The last `lines` lines of a text file, for showing the end of a run log.
pub fn log_tail(path: &Path, lines: usize) -> Vec<String> {
    let Ok(bytes) = std::fs::read(path) else {
        return Vec::new();
    };
    let text = String::from_utf8_lossy(&bytes);
    let all: Vec<&str> = text.lines().collect();
    all[all.len().saturating_sub(lines)..]
        .iter()
        .map(|line| line.to_string())
        .collect()
}

/// The templates a game Agent can be asked to run. The two that cover a whole library read the
/// missing list themselves, so they are not tied to one game.
const BATCH_TEMPLATES: [&str; 2] = ["find-missing-cheats", "organize-local-cheats"];

fn is_batch(id: &str) -> bool {
    BATCH_TEMPLATES.contains(&id)
}

/// Fields the launcher can fill without asking: the chosen game, its executable and the version
/// it reports on this device, the resources it already has, and the games still waiting for one.
fn library_fields(library: &Library, catalog: &Catalog, game: Option<i64>) -> Result<Fields> {
    let mut fields = Fields {
        platform: "Windows".into(),
        preferences: prompts::preferences(&catalog.authors),
        ..Fields::default()
    };
    let entry = game.and_then(|id| catalog.games.iter().find(|g| g.id == id));
    if let Some(entry) = entry {
        let details = library.game_details(entry.id)?;
        prompts::name_field(&mut fields, &details.title);
        if let Some(exe) = details
            .installation
            .executable
            .file_name()
            .and_then(|n| n.to_str())
        {
            fields.exe_name = exe.into();
        }
        // The installed executable is evidence; the player can still correct the field.
        let build = catalog
            .builds
            .get(&entry.id)
            .cloned()
            .or_else(|| library.game_build(entry.id).ok());
        if let Some(build) = build
            && build.unreadable.is_none()
            && !build.version.trim().is_empty()
        {
            fields.game_version = build.version;
        }
    }
    let mut lines = Vec::new();
    for resource in &catalog.resources {
        if entry.is_some_and(|e| resource.entry_id.as_deref() != Some(&e.entry_id)) {
            continue;
        }
        let view = View::new(library, catalog, resource)?;
        lines.push(prompts::resource_line(&view.resource, view.current()));
    }
    fields.resources = if lines.is_empty() {
        "未收录".into()
    } else {
        lines.join("；")
    };
    let uncollected: Vec<String> = catalog
        .games
        .iter()
        .filter(|g| !g.archived)
        .filter(|g| {
            !catalog
                .resources
                .iter()
                .any(|r| r.entry_id.as_deref() == Some(&g.entry_id))
        })
        .map(|g| format!("《{}》#{}", g.title, g.id))
        .collect();
    fields.missing_games = if uncollected.is_empty() {
        "无未收录游戏".into()
    } else {
        uncollected.join("、")
    };
    Ok(fields)
}

/// Fills the requested templates for one game, or turns over the whole library for the batch
/// ones. Typed values win over what the library provides. Nothing is imported or decided here.
pub fn prompts(
    library: &Library,
    templates: &[&str],
    game: Option<i64>,
    overrides: &[(String, String)],
) -> Result<Report> {
    Ok(draft(library, templates, game, overrides)?.1)
}

/// What one launcher-run Agent is asked to do.
pub struct RunOptions<'a> {
    pub data_dir: &'a Path,
    /// The template ID. Only `find-game-cheats` is run for the player in this version.
    pub template: &'a str,
    pub game: i64,
    /// A command template for this run only. `None` reads the player's `agent.json`.
    pub command: Option<String>,
    pub timeout: Duration,
    /// A way to end the run from elsewhere, such as a Ctrl+C handler.
    pub cancel: agent_run::Canceller,
}

/// The one template the launcher runs. The others cover a whole library or write outside the run
/// directory, so they stay a copied prompt.
pub const RUNNABLE: &str = "find-game-cheats";

/// What filling a prompt for a run produced: the text and its game, or the refusal to report.
pub enum Filled {
    Ready { text: String, game: Value },
    /// The library refused, such as a game ID that does not exist. Reported as it is.
    Refused(Report),
}

/// Fills the runnable template for one game, with the library closed before this returns. Shared by
/// the CLI run and the desktop run so both are refused for the same reasons.
pub fn fill_run(data_dir: &Path, game: i64) -> Result<Filled> {
    let library = Library::open(data_dir)?;
    let (_, report) = draft(&library, &[RUNNABLE], Some(game), &[])?;
    if report.failed() {
        return Ok(Filled::Refused(report));
    }
    let item = report.items.first().cloned().unwrap_or(Value::Null);
    Ok(Filled::Ready {
        text: item["text"].as_str().unwrap_or_default().to_owned(),
        game: item["game"].clone(),
    })
}

/// Prepares the prompt, runs the Agent under the run lock, then reports the package it left as
/// `cheats validate` would. The library is open only to fill the prompt and to validate the
/// package, never while the Agent runs. Nothing is imported and no template is saved.
pub fn run(options: &RunOptions) -> Result<Report> {
    let Some(template) = prompts::find(options.template) else {
        let mut report = Report::default();
        report.coded(
            "unknown_template",
            format!("没有模板 {}，可用：{}", options.template, template_ids()),
        );
        return Ok(report);
    };
    if template.id != RUNNABLE {
        let mut report = Report::default();
        report.coded(
            "unsupported_template",
            format!("暂时只有 {RUNNABLE} 可以代跑，{} 请照旧复制提示词", template.id),
        );
        return Ok(report);
    }
    let (filled, game) = match fill_run(options.data_dir, options.game)? {
        Filled::Ready { text, game } => (text, game),
        // A game that does not exist is refused before a run directory is made.
        Filled::Refused(report) => return Ok(report),
    };
    let command = match &options.command {
        Some(command) => command.clone(),
        None => agent_run::load_template(options.data_dir).command,
    };
    // The run directory must exist before the plan can name the paths it describes, so the filled
    // prompt is written here and replaced with the plan by `Run::write_prompt` before the Agent
    // starts.
    let started = agent_run::start(agent_run::RunRequest {
        data_dir: options.data_dir,
        game: options.game,
        command: &command,
        prompt: &filled,
        timeout: options.timeout,
        env: Vec::new(),
        headless: true,
        cancel: options.cancel.clone(),
    });
    let run = match started {
        Ok(run) => run,
        Err(error) if error.is::<agent_run::Busy>() => {
            let mut report = Report::default();
            report.coded("busy", format!("{error:#}"));
            return Ok(report);
        }
        Err(error) => return Err(error),
    };
    let run_dir = run.dir().to_owned();
    let log_path = run.log_path();
    let ended = run.wait();
    Ok(run_report(
        options.data_dir,
        template.id,
        game,
        &run_dir,
        &log_path,
        &ended,
    ))
}

/// One run as an item: how it ended and where, then the package it left validated like
/// `cheats validate`. A run with no package, or with more than one, reports that as the status
/// and keeps the explanation with the item.
fn run_report(
    data_dir: &Path,
    template: &str,
    game: Value,
    run_dir: &Path,
    log_path: &Path,
    ended: &agent_run::Ended,
) -> Report {
    let mut report = Report::default();
    let item_path = run_dir.display().to_string();
    let (manifest, located) = locate_run_manifest(run_dir);
    let location_code = located.errors.first().map(|problem| problem.code);
    let status = if let Some(error) = &ended.error {
        // An Agent that never started reports the command's failure, not a run that failed.
        report.fail("agent_not_started", error.clone(), item_path.clone());
        "failed"
    } else {
        match ended.status {
            agent_run::Status::Succeeded => match location_code {
                None => "succeeded",
                Some("ambiguous_manifest") => {
                    report.errors.extend(located.errors);
                    "ambiguous_manifest"
                }
                Some(code) => {
                    report.errors.extend(located.errors);
                    if code == "unreadable_run_dir" {
                        "failed"
                    } else {
                        "no_manifest"
                    }
                }
            },
            agent_run::Status::Failed => {
                report.fail(
                    "agent_failed",
                    "Agent 返回非零，详情见日志",
                    item_path.clone(),
                );
                "failed"
            }
            agent_run::Status::Cancelled => {
                report.fail("cancelled", "已取消", item_path.clone());
                "cancelled"
            }
            agent_run::Status::Timeout => {
                report.fail("timeout", "运行超时", item_path.clone());
                "timeout"
            }
        }
    };
    let mut item = json!({
        "template": template,
        "game": game,
        "status": status,
        "exitCode": ended.exit_code,
        "durationMs": ended.duration.as_millis() as u64,
        "runDir": run_dir.display().to_string(),
        "logPath": log_path.display().to_string(),
        "manifestPath": manifest.as_ref().map(|path| path.display().to_string()),
        "validation": Value::Null,
    });
    if let Some(manifest) = &manifest {
        match Library::open(data_dir) {
            Ok(mut library) => match import(&mut library, std::slice::from_ref(manifest), false) {
                Ok(validation) => {
                    // A package that fails validation is a failed command as well: the exit
                    // code and stderr say so without anyone having to open the item.
                    for problem in &validation.errors {
                        report.fail(problem.code, problem.message.clone(), problem.item.clone());
                    }
                    item["validation"] =
                        serde_json::to_value(validation).unwrap_or(Value::Null);
                }
                Err(error) => {
                    report.fail(code(&error), format!("{error:#}"), item_path.clone());
                }
            },
            Err(error) => {
                report.fail(code(&error), format!("{error:#}"), item_path.clone());
            }
        }
    }
    report.items.push(item);
    report
}

/// The filled report and the fields it was built from, so the GUI can show what was filled in and
/// let the player correct it before copying.
pub fn draft(
    library: &Library,
    templates: &[&str],
    game: Option<i64>,
    overrides: &[(String, String)],
) -> Result<(Fields, Report)> {
    let mut report = Report::default();
    let chosen: Vec<&Template> = if templates.is_empty() {
        prompts::TEMPLATES.iter().collect()
    } else {
        let mut chosen = Vec::new();
        for id in templates {
            match prompts::find(id) {
                Some(template) => chosen.push(template),
                None => report.fail(
                    "unknown_template",
                    format!("没有模板 {id}，可用：{}", template_ids()),
                    *id,
                ),
            }
        }
        chosen
    };
    let catalog = Catalog::load(library)?;
    let mut fields = library_fields(library, &catalog, game)?;
    // A name the caller did not provide keeps what the library filled.
    if let Err(message) = fields.overlay(overrides) {
        report.fail("invalid_field", message, Value::Null);
        return Ok((fields, report));
    }
    if let Some(id) = game
        && !catalog.games.iter().any(|g| g.id == id)
    {
        report.fail("game_not_found", format!("找不到游戏 {id}"), id);
        return Ok((fields, report));
    }
    for template in chosen {
        let mut item = json!({
            "template": template.id,
            "title": template.title(),
            "file": template.file(),
        });
        if game.is_none() && !is_batch(template.id) {
            item["status"] = json!("needs_game");
            report.items.push(item);
            continue;
        }
        if game.is_some() && is_batch(template.id) {
            item["status"] = json!("library_wide");
        } else {
            item["status"] = json!("ready");
        }
        if let Some(id) = game {
            item["game"] = json!(catalog.games.iter().find(|g| g.id == id).map(GameRow::json));
        }
        item["text"] = json!(prompts::fill(template, &fields));
        report.items.push(item);
    }
    Ok((fields, report))
}

fn template_ids() -> String {
    prompts::TEMPLATES
        .iter()
        .map(|t| t.id)
        .collect::<Vec<_>>()
        .join("、")
}

/// Writes each filled prompt under its own file name. Every target is checked before anything is
/// written, so a refused run leaves the folder exactly as it was.
pub fn write_prompts(output: &Path, items: &[Value]) -> Result<()> {
    let pending: Vec<(std::path::PathBuf, &str)> = items
        .iter()
        .filter_map(|item| Some((output.join(item["file"].as_str()?), item["text"].as_str()?)))
        .collect();
    if let Some((file, _)) = pending.iter().find(|(file, _)| file.exists()) {
        return Err(coded(
            "output_exists",
            format!("{} 已存在，请换一个输出目录", file.display()),
        ));
    }
    std::fs::create_dir_all(output)?;
    for (file, text) in pending {
        std::fs::write(file, text)?;
    }
    Ok(())
}
