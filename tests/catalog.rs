#![cfg(windows)]

use anyhow::Result;
use game_launcher::Library;
use tempfile::tempdir;

#[test]
fn upgrading_keeps_the_installation_save_locations_and_play_history() -> Result<()> {
    let data = tempdir()?;
    rusqlite::Connection::open(data.path().join("library.sqlite3"))?.execute_batch(
        "CREATE TABLE games(id INTEGER PRIMARY KEY, title TEXT, cover BLOB, archived INTEGER);
         CREATE TABLE installations(game_id INTEGER PRIMARY KEY, executable TEXT, args TEXT,
             working_directory TEXT, save_directory TEXT);
         CREATE TABLE save_sync(game_id INTEGER PRIMARY KEY, directory TEXT, last_snapshot_error TEXT);
         CREATE TABLE play_sessions(id INTEGER PRIMARY KEY, game_id INTEGER, game_pid INTEGER,
             worker_pid INTEGER, started_unix_ms INTEGER, ended_unix_ms INTEGER, duration_ms INTEGER,
             exit_code INTEGER, worker_token TEXT, game_created_at INTEGER, checkpoint_unix_ms INTEGER,
             interrupted INTEGER);
         INSERT INTO games VALUES(42,'旧游戏',NULL,0);
         INSERT INTO installations VALUES(42,'game.exe','[]',NULL,'saves');
         INSERT INTO save_sync VALUES(42,'backups',NULL);
         INSERT INTO play_sessions VALUES(7,42,1,2,100,600,500,0,NULL,NULL,NULL,0);
         PRAGMA user_version = 5;",
    )?;
    for _ in 0..2 {
        let library = Library::open(data.path())?;
        assert!(library.cheat_resources()?.is_empty());
        let game = library.game_details(42)?;
        assert_eq!(game.title, "旧游戏");
        assert_eq!(game.installation.executable.to_str(), Some("game.exe"));
        assert_eq!(
            game.installation.save_directory.unwrap().to_str(),
            Some("saves")
        );
        assert_eq!(game.save_sync.unwrap().directory.to_str(), Some("backups"));
        assert_eq!(serde_json::to_value(library.sessions(42)?)?[0]["id"], 7);
        assert_eq!(library.play_stats(42)?.total_played_ms, 500);
    }
    Ok(())
}

use game_launcher::catalog::*;

fn source() -> Metadata {
    Metadata {
        name: "示例".into(),
        kind: Kind::Ct,
        author: "作者".into(),
        source_url: "https://example.com/table".into(),
        tags: vec!["收藏".into()],
        ..Default::default()
    }
}

fn release(channel: &str) -> VersionData {
    VersionData {
        release: "1.2".into(),
        game_version: "1.03".into(),
        channel: channel.into(),
        evidence: "作者说明".into(),
        files: vec![FileRef {
            path: "示例.ct".into(),
            object_id: "fixture".into(),
        }],
        entry_path: Some("示例.ct".into()),
        ..Default::default()
    }
}

#[test]
fn completing_an_unlinked_source_keeps_its_identity_and_version_history() -> Result<()> {
    let data = tempdir()?;
    let mut library = Library::open(data.path())?;
    let id = library.create_cheat(&source(), None)?;
    assert!(library.cheat_versions(&id)?.is_empty());
    let first = library.append_cheat_version(&id, Kind::Ct, &release("Steam"))?;
    let mut edit = release("Steam");
    edit.personal = true;
    edit.parent_id = Some(first.clone());
    edit.instructions = "个人说明".into();
    let second = library.append_cheat_version(&id, Kind::Ct, &edit)?;
    assert_ne!(first, second);
    let other = library.create_cheat(&source(), None)?;
    assert_ne!(id, other);
    assert!(
        library
            .append_cheat_version(&other, Kind::Ct, &edit)
            .is_err()
    );
    drop(library);

    let library = Library::open(data.path())?;
    let resources = library.cheat_resources()?;
    assert_eq!(resources[0].id, id);
    assert_eq!(resources[0].entry_id, None);
    assert_eq!(resources[0].metadata, source());
    let versions = library.cheat_versions(&id)?;
    assert_eq!(versions.len(), 2);
    assert_eq!(versions[0].id, first);
    assert_eq!(versions[0].data, release("Steam"));
    assert_eq!(versions[1].id, second);
    assert_eq!(versions[1].data, edit);
    assert!(library.cheat_versions(&other)?.is_empty());
    Ok(())
}

fn add_game(library: &mut Library) -> Result<i64> {
    Ok(library
        .add(
            "同名".into(),
            game_launcher::Installation {
                executable: std::env::current_exe()?,
                args: vec![],
                working_directory: None,
                save_directory: None,
            },
            None,
        )?
        .id)
}

#[test]
fn same_title_games_keep_separate_defaults_across_uninstall_and_reassociation() -> Result<()> {
    let data = tempdir()?;
    let mut library = Library::open(data.path())?;
    let steam = add_game(&mut library)?;
    let gog = add_game(&mut library)?;
    let a = library.create_cheat(&source(), Some(steam))?;
    let b = library.create_cheat(&source(), Some(gog))?;
    let first = library.append_cheat_version(&a, Kind::Ct, &release("Steam"))?;
    let other = library.append_cheat_version(&b, Kind::Ct, &release("GOG"))?;
    library.set_cheat_default(steam, Scope::Shared, Some(&first))?;
    library.set_cheat_default(gog, Scope::Shared, Some(&other))?;
    let next = library.append_cheat_version(&a, Kind::Ct, &VersionData { release: "1.3".into(), ..release("Steam") })?;
    assert_eq!(
        library.cheat_defaults(steam)?.effective(),
        Some(first.as_str())
    );
    assert!(
        library
            .set_cheat_default(steam, Scope::Shared, Some(&other))
            .is_err()
    );
    library.set_cheat_default(steam, Scope::Local, Some(&next))?;
    drop(library);

    // Simulate removal of just the installation. The launcher has no uninstall command.
    rusqlite::Connection::open(data.path().join("library.sqlite3"))?
        .execute("DELETE FROM installations WHERE game_id = ?1", [steam])?;
    let mut library = Library::open(data.path())?;
    let defaults = library.cheat_defaults(steam)?;
    assert_eq!(defaults.shared.as_deref(), Some(first.as_str()));
    assert_eq!(defaults.effective(), Some(next.as_str()));
    library.set_cheat_default(steam, Scope::Local, None)?;
    assert_eq!(
        library.cheat_defaults(steam)?.effective(),
        Some(first.as_str())
    );
    library.set_cheat_default(steam, Scope::Local, Some(&next))?;
    library.detach_game_cheats(steam)?;
    assert_eq!(library.cheat_resources()?[0].entry_id, None);
    assert_eq!(library.cheat_defaults(steam)?, Defaults::default());
    let readded = add_game(&mut library)?;
    assert_eq!(library.cheat_resources()?[0].entry_id, None);
    library.associate_cheat(&a, Some(readded))?;
    assert_eq!(library.cheat_defaults(readded)?, Defaults::default());
    library.set_cheat_default(readded, Scope::Shared, Some(&first))?;
    assert_eq!(library.cheat_versions(&a)?.len(), 2);
    assert_eq!(
        library.cheat_defaults(gog)?.effective(),
        Some(other.as_str())
    );
    Ok(())
}

#[test]
fn merging_entries_releases_the_hidden_entry_collection_without_changing_target_defaults()
-> Result<()> {
    let data = tempdir()?;
    let mut library = Library::open(data.path())?;
    let old = add_game(&mut library)?;
    let target = add_game(&mut library)?;
    let a = library.create_cheat(&source(), Some(old))?;
    let b = library.create_cheat(&source(), Some(target))?;
    let first = library.append_cheat_version(&a, Kind::Ct, &release("Steam"))?;
    let second = library.append_cheat_version(&b, Kind::Ct, &release("GOG"))?;
    library.set_cheat_default(old, Scope::Local, Some(&first))?;
    library.set_cheat_default(target, Scope::Shared, Some(&second))?;
    library.set_archived(old, true)?;
    assert_eq!(
        library.cheat_defaults(old)?.effective(),
        Some(first.as_str())
    );
    library.set_archived(old, false)?;

    game_launcher::associate_game(
        data.path(),
        old,
        target,
        Some(game_launcher::InstallationChoice::Target),
    )?;
    assert_eq!(library.cheat_resources()?[0].entry_id, None);
    assert!(library.associate_cheat(&a, Some(old)).is_err());
    library.associate_cheat(&a, Some(target))?;
    assert_eq!(
        library.cheat_defaults(target)?.effective(),
        Some(second.as_str())
    );
    assert_eq!(library.cheat_versions(&a)?[0].id, first);
    Ok(())
}

#[test]
fn moving_one_resource_only_clears_defaults_that_point_to_its_versions() -> Result<()> {
    let data = tempdir()?;
    let mut library = Library::open(data.path())?;
    let game = add_game(&mut library)?;
    let target = add_game(&mut library)?;
    let a = library.create_cheat(&source(), Some(game))?;
    let b = library.create_cheat(&source(), Some(game))?;
    let first = library.append_cheat_version(&a, Kind::Ct, &release("Steam"))?;
    let second = library.append_cheat_version(&b, Kind::Ct, &release("Steam"))?;
    library.set_cheat_default(game, Scope::Shared, Some(&first))?;
    library.set_cheat_default(game, Scope::Local, Some(&second))?;
    assert!(library.associate_cheat(&b, Some(-1)).is_err());
    assert_eq!(
        library.cheat_defaults(game)?.effective(),
        Some(second.as_str())
    );
    library.associate_cheat(&b, Some(target))?;
    assert_eq!(
        library.cheat_resources()?[1].entry_id,
        Some(library.shared_entry_id(target)?)
    );
    assert_eq!(
        library.cheat_defaults(game)?.effective(),
        Some(first.as_str())
    );
    assert_eq!(library.cheat_defaults(target)?, Defaults::default());
    Ok(())
}

#[test]
fn completing_a_generic_link_changes_type_only_when_the_version_is_saved() -> Result<()> {
    let data = tempdir()?;
    let mut library = Library::open(data.path())?;
    let mut link = source();
    link.kind = Kind::Link;
    let id = library.create_cheat(&link, None)?;
    let mut invalid = release("Steam");
    invalid.parent_id = Some("missing".into());
    assert!(
        library
            .append_cheat_version(&id, Kind::Ct, &invalid)
            .is_err()
    );
    assert_eq!(library.cheat_resources()?[0].metadata, link);
    let version = library.append_cheat_version(&id, Kind::Ct, &release("Steam"))?;
    assert!(
        library
            .append_cheat_version(&id, Kind::Trainer, &release("Steam"))
            .is_err()
    );
    let resources = library.cheat_resources()?;
    assert_eq!(resources[0].id, id);
    assert_eq!(resources[0].metadata, source());
    let versions = library.cheat_versions(&id)?;
    assert_eq!(versions.len(), 1);
    assert_eq!(versions[0].id, version);
    Ok(())
}
