#![cfg(windows)]
//! Compatibility between a resource version and the game build on this device: what the player
//! verified, what changed since, and when nothing can be read. Trust and source status are
//! separate decisions and never stand in for compatibility.

use anyhow::Result;
use game_launcher::{
    Installation, Library,
    catalog::Scope,
    compatibility::{CompatibilityMark, CompatibilityReason, CompatibilityState},
    packages::validate_package,
};
use serde_json::{Value, json};
use std::fs;
use std::path::Path;
use std::process::{Command, Output};
use tempfile::tempdir;

const CLI: &str = env!("CARGO_BIN_EXE_game-launcher");

fn invoke(data: &Path, args: &[&str]) -> Output {
    Command::new(CLI)
        .env("GAME_LAUNCHER_DATA_DIR", data)
        .args(args)
        .output()
        .unwrap()
}

/// Runs a cheats command in JSON mode and requires a clean result.
fn ok(data: &Path, args: &[&str]) -> Value {
    let mut all = vec!["cheats"];
    all.extend_from_slice(args);
    all.push("--json");
    let output = invoke(data, &all);
    let stdout = String::from_utf8(output.stdout).unwrap();
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(output.status.success(), "{stdout} {stderr}");
    assert!(stderr.is_empty(), "{stderr}");
    serde_json::from_str(stdout.trim()).unwrap_or_else(|e| panic!("{e}: {stdout}"))
}

fn add_cli(data: &Path, title: &str, exe: &Path) -> i64 {
    let output = invoke(data, &["add", title, exe.to_str().unwrap()]);
    assert!(output.status.success());
    serde_json::from_slice::<Value>(&output.stdout).unwrap()["id"]
        .as_i64()
        .unwrap()
}

fn write_package(dir: &Path, manifest: Value, ct: &[u8]) {
    fs::create_dir_all(dir).unwrap();
    fs::write(dir.join("Example.CT"), ct).unwrap();
    fs::write(dir.join("manifest.json"), manifest.to_string()).unwrap();
}

fn import_cli(data: &Path, dir: &Path) -> Value {
    ok(
        data,
        &["import", "--manifest", dir.to_str().unwrap()],
    )["items"][0]
        .clone()
}

/// A game entry whose executable is a plain file, so its content is the only build signal.
fn game_with_exe(library: &mut Library, exe: &Path, title: &str) -> Result<(i64, String, String)> {
    let game = library
        .add(
            title.into(),
            Installation {
                executable: exe.to_owned(),
                args: vec![],
                working_directory: None,
                save_directory: None,
            },
            None,
        )?
        .id;
    let root = exe.parent().unwrap();
    let dir = root.join(format!("package-{game}"));
    fs::create_dir_all(&dir)?;
    fs::write(dir.join("Example.CT"), b"<CheatTable/>")?;
    fs::write(
        dir.join("manifest.json"),
        serde_json::json!({
            "schemaVersion": 1,
            "gameId": game,
            "name": "Example Table",
            "type": "ct",
            "files": ["Example.CT"],
            "entry": "Example.CT",
            "compatibility": "unverified"
        })
        .to_string(),
    )?;
    let package = validate_package(&dir, None)?;
    library.import_package(&package)?;
    let resource = library
        .cheat_resources()?
        .into_iter()
        .find(|r| r.metadata.name == "Example Table")
        .unwrap()
        .id;
    let version = library.cheat_versions(&resource)?[0].id.clone();
    Ok((game, resource, version))
}

#[test]
fn a_verified_version_goes_stale_when_the_game_file_changes_but_keeps_its_default_and_history()
-> Result<()> {
    let dir = tempdir()?;
    let exe = dir.path().join("Game.exe");
    fs::write(&exe, b"build one")?;
    let mut library = Library::open(&dir.path().join("db"))?;
    let (game, resource, version) = game_with_exe(&mut library, &exe, "Game")?;
    library.set_cheat_default(game, Scope::Shared, Some(&version))?;
    library.set_cheat_compatibility(game, &version, Some(CompatibilityMark::Verified))?;

    let build = library.game_build(game)?;
    assert_eq!(build.unreadable, None);
    assert!(!build.fingerprint.is_empty());
    let fresh = library.cheat_compatibility(game, &version, &build)?;
    assert_eq!(fresh.state, CompatibilityState::Verified);
    assert_eq!(fresh.reason, None);
    assert!(fresh.verified_unix_ms.is_some());

    // Same reported version (this executable has none), different file content.
    fs::write(&exe, b"build two")?;
    let changed = library.game_build(game)?;
    assert_ne!(changed.fingerprint, build.fingerprint);
    let compatibility = library.cheat_compatibility(game, &version, &changed)?;
    assert_eq!(compatibility.state, CompatibilityState::Stale);
    assert_eq!(
        compatibility.reason,
        Some(CompatibilityReason::GameFileChanged)
    );

    // The change is a prompt to review; it never rewrites the default or the history.
    assert_eq!(
        library.cheat_defaults(game)?.shared.as_deref(),
        Some(version.as_str())
    );
    assert_eq!(library.cheat_versions(&resource)?.len(), 1);
    Ok(())
}

#[test]
fn a_new_version_does_not_inherit_the_verified_mark_of_the_old_one() -> Result<()> {
    let dir = tempdir()?;
    let exe = dir.path().join("Game.exe");
    fs::write(&exe, b"build")?;
    let mut library = Library::open(&dir.path().join("db"))?;
    let (game, resource, version) = game_with_exe(&mut library, &exe, "Game")?;
    library.set_cheat_compatibility(game, &version, Some(CompatibilityMark::Verified))?;

    // A second release with different content.
    let dir2 = dir.path().join("package-second");
    fs::create_dir_all(&dir2)?;
    fs::write(dir2.join("Example.CT"), b"<CheatTable v2/>")?;
    fs::write(
        dir2.join("manifest.json"),
        serde_json::json!({
            "schemaVersion": 1,
            "resourceId": resource,
            "name": "Example Table",
            "type": "ct",
            "files": ["Example.CT"],
            "entry": "Example.CT",
            "resourceVersion": "2.0"
        })
        .to_string(),
    )?;
    library.import_package(&validate_package(&dir2, None)?)?;
    let build = library.game_build(game)?;
    let versions = library.cheat_versions(&resource)?;
    let second = versions.last().unwrap();
    assert_ne!(second.id, version);
    assert_eq!(
        library
            .cheat_compatibility(game, &second.id, &build)?
            .state,
        CompatibilityState::Unverified
    );
    assert_eq!(
        library.cheat_compatibility(game, &version, &build)?.state,
        CompatibilityState::Verified
    );
    Ok(())
}

#[test]
fn an_unreadable_game_file_reports_unknown_instead_of_guessing() -> Result<()> {
    let dir = tempdir()?;
    let exe = dir.path().join("Game.exe");
    fs::write(&exe, b"build")?;
    let mut library = Library::open(&dir.path().join("db"))?;
    let (game, _, version) = game_with_exe(&mut library, &exe, "Game")?;
    library.set_cheat_compatibility(game, &version, Some(CompatibilityMark::Verified))?;

    fs::remove_file(&exe)?;
    let build = library.game_build(game)?;
    assert!(build.unreadable.is_some());
    assert!(build.fingerprint.is_empty());
    let compatibility = library.cheat_compatibility(game, &version, &build)?;
    assert_eq!(compatibility.state, CompatibilityState::Unknown);
    assert_eq!(
        compatibility.reason,
        Some(CompatibilityReason::ExeUnreadable)
    );
    Ok(())
}

#[test]
fn a_player_mark_of_invalid_survives_and_stops_the_cheat_launch() -> Result<()> {
    let dir = tempdir()?;
    let exe = dir.path().join("Game.exe");
    fs::write(&exe, b"build")?;
    let mut library = Library::open(&dir.path().join("db"))?;
    let (game, _, version) = game_with_exe(&mut library, &exe, "Game")?;
    library.set_cheat_default(game, Scope::Shared, Some(&version))?;
    library.set_cheat_compatibility(game, &version, Some(CompatibilityMark::Invalid))?;

    let build = library.game_build(game)?;
    assert_eq!(
        library.cheat_compatibility(game, &version, &build)?.state,
        CompatibilityState::Invalid
    );
    let plan = library.cheat_plan(game)?;
    assert!(plan.tool.is_none());
    assert!(
        plan.reason.as_deref().unwrap_or_default().contains("失效"),
        "{:?}",
        plan.reason
    );

    // Clearing the mark returns the version to waiting for review.
    library.set_cheat_compatibility(game, &version, None)?;
    let build = library.game_build(game)?;
    assert_eq!(
        library.cheat_compatibility(game, &version, &build)?.state,
        CompatibilityState::Unverified
    );
    Ok(())
}

#[test]
fn a_changed_game_stops_the_cheat_launch_until_the_version_is_confirmed_again() -> Result<()> {
    let dir = tempdir()?;
    let exe = dir.path().join("Game.exe");
    fs::write(&exe, b"build one")?;
    let mut library = Library::open(&dir.path().join("db"))?;
    let (game, _, version) = game_with_exe(&mut library, &exe, "Game")?;
    library.set_cheat_default(game, Scope::Shared, Some(&version))?;
    library.set_cheat_compatibility(game, &version, Some(CompatibilityMark::Verified))?;
    assert!(library.cheat_plan(game)?.tool.is_some());

    fs::write(&exe, b"build two")?;
    let plan = library.cheat_plan(game)?;
    assert!(plan.tool.is_none());
    let reason = plan.reason.unwrap_or_default();
    assert!(reason.contains("游戏文件已变化"), "{reason}");
    assert!(reason.contains("待重新验证"), "{reason}");

    // Reconfirming against the new build lets the same default open again.
    library.set_cheat_compatibility(game, &version, Some(CompatibilityMark::Verified))?;
    assert!(library.cheat_plan(game)?.tool.is_some());
    Ok(())
}

#[test]
fn the_cli_reports_the_same_marks_and_candidate_changes_without_moving_the_default() {
    let data = tempdir().unwrap();
    let work = tempdir().unwrap();
    let exe = data.path().join("Game.exe");
    fs::write(&exe, b"build one").unwrap();
    let game = add_cli(data.path(), "Example Game", &exe);

    let first_dir = work.path().join("v1");
    write_package(
        &first_dir,
        json!({
            "schemaVersion": 1, "gameId": game, "name": "Example Table", "type": "ct",
            "files": ["Example.CT"], "entry": "Example.CT", "author": "Rose",
            "sourceUrl": "https://example.com/table", "resourceVersion": "1.2",
            "game": {"name": "Example Game", "channel": "Steam", "version": "1.03"}
        }),
        b"<CheatTable/>",
    );
    let first = import_cli(data.path(), &first_dir);
    let resource = first["resourceId"].as_str().unwrap().to_owned();
    let version = first["versionId"].as_str().unwrap().to_owned();

    let second_dir = work.path().join("v2");
    write_package(
        &second_dir,
        json!({
            "schemaVersion": 1, "resourceId": resource, "name": "Example Table", "type": "ct",
            "files": ["Example.CT"], "entry": "Example.CT", "author": "Rose",
            "sourceUrl": "https://example.com/table", "resourceVersion": "2.0",
            "game": {"name": "Example Game", "channel": "Steam", "version": "1.04"},
            "evidence": "社区反馈：适用 1.04"
        }),
        b"<CheatTable v2/>",
    );
    let second = import_cli(data.path(), &second_dir);
    let second_id = second["versionId"].as_str().unwrap().to_owned();
    assert_ne!(second_id, version);

    {
        let mut library = Library::open(data.path()).unwrap();
        library
            .set_cheat_default(game, Scope::Shared, Some(&version))
            .unwrap();
        library
            .set_cheat_compatibility(game, &version, Some(CompatibilityMark::Verified))
            .unwrap();
    }

    let info = ok(data.path(), &["info", &resource]);
    let item = &info["items"][0];
    assert_eq!(item["versions"][0]["compatibility"], "verified");
    assert!(item["versions"][0]["verifiedAt"].is_number());
    assert_eq!(item["versions"][0]["verifiedGameVersion"], "");
    let old_build = item["gameBuild"]["fingerprint"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_eq!(old_build.len(), 64);
    assert_eq!(item["gameBuild"]["unreadable"], Value::Null);

    // The same reported version, different executable content.
    fs::write(&exe, b"build two").unwrap();
    let info = ok(data.path(), &["info", &resource]);
    let item = &info["items"][0];
    assert_eq!(item["versions"][0]["compatibility"], "stale");
    assert_eq!(
        item["versions"][0]["compatibilityReason"],
        "game_file_changed"
    );
    assert_ne!(item["gameBuild"]["fingerprint"], old_build.as_str());
    assert_eq!(item["currentVersionId"], version, "the default stays");
    assert_eq!(
        item["versions"][1]["compatibility"], "unverified",
        "a new version never inherits an older mark"
    );

    let outdated = ok(data.path(), &["outdated"]);
    let entry = outdated["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["resourceId"] == resource)
        .unwrap();
    assert!(
        entry["reasons"]
            .as_array()
            .unwrap()
            .contains(&json!("game_changed"))
    );
    assert_eq!(entry["currentCompatibility"]["state"], "stale");
    assert_eq!(
        entry["currentCompatibility"]["reason"],
        "game_file_changed"
    );
    assert_eq!(entry["candidates"], json!([second_id]));
    let detail = entry["candidateDetails"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["versionId"] == second_id)
        .unwrap();
    assert_eq!(detail["release"], "2.0");
    assert_eq!(detail["gameVersion"], "1.04");
    assert_eq!(detail["channel"], "Steam");
    assert_eq!(detail["evidence"], "社区反馈：适用 1.04");
    assert_eq!(detail["compatibility"], "unverified");
    assert_eq!(detail["files"], 1);

    // When the executable disappears, the same version reports unknown rather than a guess.
    fs::remove_file(&exe).unwrap();
    let info = ok(data.path(), &["info", &resource]);
    assert_eq!(info["items"][0]["versions"][0]["compatibility"], "unknown");
    assert_eq!(
        info["items"][0]["versions"][0]["compatibilityReason"],
        "exe_unreadable"
    );
    assert!(info["items"][0]["gameBuild"]["unreadable"].is_string());
}

#[test]
fn a_dead_source_and_a_player_mark_are_reported_separately() {
    let data = tempdir().unwrap();
    let work = tempdir().unwrap();
    let exe = data.path().join("Game.exe");
    fs::write(&exe, b"build").unwrap();
    let game = add_cli(data.path(), "Example Game", &exe);
    let dir = work.path().join("v1");
    write_package(
        &dir,
        json!({
            "schemaVersion": 1, "gameId": game, "name": "Example Table", "type": "ct",
            "files": ["Example.CT"], "entry": "Example.CT",
            "sourceUrl": "https://example.com/table", "resourceVersion": "1.2"
        }),
        b"<CheatTable/>",
    );
    let first = import_cli(data.path(), &dir);
    let resource = first["resourceId"].as_str().unwrap().to_owned();
    let version = first["versionId"].as_str().unwrap().to_owned();
    {
        let mut library = Library::open(data.path()).unwrap();
        library
            .set_cheat_compatibility(game, &version, Some(CompatibilityMark::Verified))
            .unwrap();
    }

    // The source is reported dead; that says nothing about compatibility.
    let dead = work.path().join("dead");
    write_package(
        &dead,
        json!({
            "schemaVersion": 1, "gameId": game, "name": "Example Table", "type": "ct",
            "files": ["Example.CT"], "entry": "Example.CT",
            "sourceUrl": "https://example.com/table", "sourceStatus": "dead",
            "resourceVersion": "1.2"
        }),
        b"<CheatTable/>",
    );
    ok(
        data.path(),
        &["update", &resource, "--manifest", dead.to_str().unwrap()],
    );
    let info = ok(data.path(), &["info", &resource]);
    assert_eq!(info["items"][0]["sourceStatus"], "dead");
    assert_eq!(
        info["items"][0]["versions"][0]["compatibility"], "verified",
        "a dead source is not a compatibility verdict"
    );

    // The player's own verdict is tracked as its own state.
    Library::open(data.path())
        .unwrap()
        .set_cheat_compatibility(game, &version, Some(CompatibilityMark::Invalid))
        .unwrap();
    let info = ok(data.path(), &["info", &resource]);
    assert_eq!(info["items"][0]["sourceStatus"], "dead");
    assert_eq!(info["items"][0]["versions"][0]["compatibility"], "invalid");
    let outdated = ok(data.path(), &["outdated"]);
    let entry = &outdated["items"][0];
    let reasons = entry["reasons"].as_array().unwrap();
    assert!(reasons.contains(&json!("source_dead")));
    assert!(reasons.contains(&json!("marked_invalid")));
    assert_eq!(entry["currentCompatibility"]["state"], "invalid");
}

#[test]
fn prompts_fill_the_installed_executable_version() {
    let data = tempdir().unwrap();
    let exe = data.path().join("Game.exe");
    fs::copy(r"C:\Windows\System32\hostname.exe", &exe).unwrap();
    let game = add_cli(data.path(), "Example Game", &exe).to_string();
    let answer = ok(
        data.path(),
        &["prompts", "--game", &game, "--template", "find-game-cheats"],
    );
    let text = answer["items"][0]["text"].as_str().unwrap();
    let line = text
        .lines()
        .find(|line| line.contains("已知游戏版本"))
        .unwrap();
    assert!(!line.contains("未提供"), "{line}");
    assert!(
        line.chars().any(|c| c.is_ascii_digit()),
        "the detected version is filled: {line}"
    );
}
