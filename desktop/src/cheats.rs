use super::Desktop;
use game_launcher::{
    Library,
    catalog::{Defaults, Metadata, Scope, Version},
    packages,
};
use serde::{Deserialize, Serialize};
use tauri::State;

#[derive(Serialize)]
pub(super) struct Catalog {
    games: Vec<Entry>,
    resources: Vec<Item>,
}

#[derive(Serialize)]
struct Entry {
    id: i64,
    title: String,
    archived: bool,
    entry_id: String,
    defaults: Defaults,
}

#[derive(Serialize)]
struct Item {
    id: String,
    entry_id: Option<String>,
    metadata: Metadata,
    versions: Vec<Version>,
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
}

fn catalog(library: &Library) -> anyhow::Result<Catalog> {
    let mut games = Vec::new();
    for archived in [false, true] {
        for game in library.browse(archived, false)? {
            games.push(Entry {
                id: game.id,
                title: game.title,
                archived,
                entry_id: library.shared_entry_id(game.id)?,
                defaults: library.cheat_defaults(game.id)?,
            });
        }
    }
    let mut resources = Vec::new();
    for resource in library.cheat_resources()? {
        resources.push(Item {
            versions: library.cheat_versions(&resource.id)?,
            id: resource.id,
            entry_id: resource.entry_id,
            metadata: resource.metadata,
        });
    }
    Ok(Catalog { games, resources })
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
    }
}

#[tauri::command]
pub(super) fn cheat_catalog(state: State<'_, Desktop>) -> Result<Catalog, String> {
    let library = state.library.lock().map_err(|e| e.to_string())?;
    catalog(&library).map_err(|e| format!("{e:#}"))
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

#[cfg(test)]
mod tests {
    use super::*;
    use game_launcher::{
        Installation,
        catalog::{Kind, VersionData},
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
}
