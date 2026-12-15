//! The `cheats` command contract for external Agents. Every command builds one report; nothing
//! here can grant trust, run a file, delete a resource or change a default.
use crate::Library;
use crate::catalog::{Defaults, Kind, Resource, SourceStatus, Version};
use crate::packages::{self, EntryRequired, Package, UnsupportedSchema};
use anyhow::Result;
use serde::Serialize;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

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

    fn fail(&mut self, code: &'static str, message: impl Into<String>, item: impl Into<Value>) {
        self.errors.push(Problem {
            code,
            message: message.into(),
            item: item.into(),
        });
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
        Ok(Self {
            games,
            resources: library.cheat_resources()?,
            conflicts: library.cheat_conflicts()?,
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
    versions: Vec<Version>,
    defaults: Defaults,
}

impl<'a> View<'a> {
    fn new(library: &Library, catalog: &'a Catalog, resource: &'a Resource) -> Result<Self> {
        let game = catalog.game(resource.entry_id.as_deref());
        Ok(Self {
            resource,
            game,
            versions: library.cheat_versions(&resource.id)?,
            defaults: match game {
                Some(game) => library.cheat_defaults(game.id)?,
                None => Defaults::default(),
            },
        })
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
        let mut value = json!({
            "versionId": v.id,
            "release": d.release,
            "gameVersion": d.game_version,
            "channel": d.channel,
            "availability": library.cheat_availability(&v.id)?,
            // Compatibility is only ever set by the player; a new version starts unverified.
            "compatibility": "unverified",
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
        value["sourceUrl"] = json!(m.source_url);
        value["sourceStatus"] = json!(m.source_status);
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

/// Resources whose source failed, or with candidate versions newer than the chosen default.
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

/// Imports each manifest atomically, or with `write` off only reports what would happen.
/// Statuses: `new`, `candidate` (appended, defaults unchanged), `duplicate` (already there) and
/// `needs_match` (a same-named game exists; set gameId, or remove game to keep it unlinked).
pub fn import(library: &mut Library, paths: &[PathBuf], write: bool) -> Result<Report> {
    let mut report = Report::default();
    // Loaded once: resources imported by earlier items take their game from the manifest.
    let catalog = Catalog::load(library)?;
    for path in paths {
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
