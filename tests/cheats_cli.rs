#![cfg(windows)]
//! Contract of `game-launcher cheats` for external Agents: stdout, stderr and exit codes.

use game_launcher::{Library, catalog::Scope};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use tempfile::TempDir;

const CLI: &str = env!("CARGO_BIN_EXE_game-launcher");
/// A harmless stand-in for the player's Agent CLI, shipped only for tests.
const FAKE_AGENT: &str = env!("CARGO_BIN_EXE_game-launcher-fake-agent");

fn invoke(data: &Path, args: &[&str]) -> Output {
    Command::new(CLI)
        .env("GAME_LAUNCHER_DATA_DIR", data)
        .args(args)
        .output()
        .unwrap()
}

/// Runs `cheats` in JSON mode with extra environment for the Agent the run starts.
fn run_with_env(data: &Path, args: &[&str], env: &[(&str, &str)]) -> Answer {
    let mut all = vec!["cheats"];
    all.extend_from_slice(args);
    all.push("--json");
    let output = Command::new(CLI)
        .env("GAME_LAUNCHER_DATA_DIR", data)
        .envs(env.iter().copied())
        .args(&all)
        .output()
        .unwrap();
    answer(output)
}

struct Answer {
    code: i32,
    body: Value,
    stderr: String,
}

/// Parses one cheats answer: stdout must be exactly one JSON object with the report shape.
fn answer(output: Output) -> Answer {
    let stdout = String::from_utf8(output.stdout).unwrap();
    let body: Value = serde_json::from_str(stdout.trim()).unwrap_or_else(|e| panic!("{e}: {stdout}"));
    assert_eq!(stdout.trim().lines().count(), 1, "{stdout}");
    assert_eq!(body["schemaVersion"], 1);
    assert!(body["items"].is_array() && body["errors"].is_array(), "{body}");
    Answer {
        code: output.status.code().unwrap(),
        body,
        stderr: String::from_utf8(output.stderr).unwrap(),
    }
}

/// Runs a cheats command in JSON mode. Stdout must be exactly one JSON object.
fn cheats(data: &Path, args: &[&str]) -> Answer {
    let mut all = vec!["cheats"];
    all.extend_from_slice(args);
    all.push("--json");
    answer(invoke(data, &all))
}

/// A successful command: exit 0, no errors, nothing on stderr.
fn ok(data: &Path, args: &[&str]) -> Value {
    let answer = cheats(data, args);
    assert_eq!(answer.code, 0, "{} {}", answer.body, answer.stderr);
    assert_eq!(answer.body["errors"], json!([]));
    assert_eq!(answer.stderr, "");
    answer.body
}

fn add_game(data: &Path, title: &str) -> i64 {
    let exe = data.join("game.exe");
    // A readable executable keeps compatibility at the initial "unverified" state.
    std::fs::write(&exe, b"game").unwrap();
    let output = invoke(data, &["add", title, exe.to_str().unwrap()]);
    assert!(output.status.success());
    serde_json::from_slice::<Value>(&output.stdout).unwrap()["id"]
        .as_i64()
        .unwrap()
}

fn package(root: &Path, name: &str, manifest: Value, files: &[(&str, &[u8])]) -> String {
    let dir = root.join(name);
    std::fs::create_dir_all(&dir).unwrap();
    for (path, bytes) in files {
        let path = dir.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, bytes).unwrap();
    }
    std::fs::write(dir.join("manifest.json"), manifest.to_string()).unwrap();
    dir.to_str().unwrap().into()
}

fn table(game: i64, release: &str) -> Value {
    json!({
        "schemaVersion": 1,
        "gameId": game,
        "game": {"name": "Example Game", "channel": "Steam", "version": "1.03"},
        "name": "Example Table",
        "type": "ct",
        "author": "Example Author",
        "sourceUrl": "https://example.com/table",
        "resourceVersion": release,
        "files": ["Example.CT"],
        "entry": "Example.CT",
        "features": [{"original": "Example option", "zh": "", "hotkey": "Num 1", "note": "", "source": "README.md"}],
        "compatibility": "unverified"
    })
}

fn files_snapshot(data: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    let mut files: Vec<_> = std::fs::read_dir(data)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.is_file() && !p.ends_with("update.lock"))
        .map(|p| (p.clone(), std::fs::read(p).unwrap()))
        .collect();
    files.sort();
    files
}

#[test]
fn validation_writes_nothing_and_a_repeated_import_is_idempotent() {
    let data = TempDir::new().unwrap();
    let packages = TempDir::new().unwrap();
    let game = add_game(data.path(), "Example Game");
    let path = package(packages.path(), "v1", table(game, "1.2"), &[("Example.CT", b"<CheatTable/>")]);
    let before = files_snapshot(data.path());

    let checked = ok(data.path(), &["validate", "--manifest", &path]);
    let item = &checked["items"][0];
    assert_eq!(item["status"], "new");
    assert_eq!(item["resourceId"], Value::Null);
    assert_eq!(item["game"]["id"], game);
    assert_eq!(item["item"], path);
    assert!(item["fingerprint"].as_str().unwrap().starts_with("preview-v1:"));
    assert_eq!(ok(data.path(), &["list"])["items"], json!([]));
    assert_eq!(files_snapshot(data.path()), before, "validation must not write");

    let first = ok(data.path(), &["import", "--manifest", &path]);
    let imported = &first["items"][0];
    assert_eq!(imported["status"], "new");
    assert_eq!(imported["similar"], json!([]), "a new resource is not similar to itself");
    let resource = imported["resourceId"].as_str().unwrap().to_owned();
    let version = imported["versionId"].as_str().unwrap().to_owned();

    for command in ["validate", "import"] {
        let again = ok(data.path(), &[command, "--manifest", &path]);
        assert_eq!(again["items"][0]["status"], "duplicate", "{command}");
        assert_eq!(again["items"][0]["resourceId"], resource.as_str());
        assert_eq!(again["items"][0]["versionId"], version.as_str());
    }
    let list = ok(data.path(), &["list"]);
    assert_eq!(list["items"].as_array().unwrap().len(), 1);
    let listed = &list["items"][0];
    assert_eq!(listed["resourceId"], resource.as_str());
    assert_eq!(listed["game"]["title"], "Example Game");
    assert_eq!(listed["versions"][0]["versionId"], version.as_str());
    assert_eq!(listed["versions"][0]["availability"], "complete");
    assert_eq!(listed["versions"][0]["compatibility"], "unverified");

    let info = ok(data.path(), &["info", &resource]);
    assert_eq!(info["items"][0]["versions"][0]["files"], json!(["Example.CT"]));
    assert_eq!(info["items"][0]["versions"][0]["features"][0]["hotkey"], "Num 1");
}

#[test]
fn partial_failures_are_reported_per_item_with_a_nonzero_exit() {
    let data = TempDir::new().unwrap();
    let packages = TempDir::new().unwrap();
    let game = add_game(data.path(), "Example Game");
    let good = package(packages.path(), "good", table(game, "1.2"), &[("Example.CT", b"ct")]);
    let mut newer = table(game, "1.2");
    newer["schemaVersion"] = json!(2);
    newer["somethingNew"] = json!(true);
    let newer = package(packages.path(), "newer", newer, &[("Example.CT", b"ct")]);
    let mut escape = table(game, "1.2");
    escape["files"] = json!(["../Example.CT"]);
    escape["entry"] = json!("../Example.CT");
    let escape = package(packages.path(), "escape", escape, &[]);
    let missing = packages.path().join("absent").to_str().unwrap().to_owned();
    let loose = packages.path().join("loose.ct");
    std::fs::write(&loose, b"ct").unwrap();
    let loose = loose.to_str().unwrap().to_owned();

    let paths = [&good, &newer, &escape, &missing, &loose];
    let mut args = vec!["import"];
    for path in paths {
        args.extend(["--manifest", path.as_str()]);
    }
    let answer = cheats(data.path(), &args);
    assert_eq!(answer.code, 1);
    assert_eq!(answer.body["items"].as_array().unwrap().len(), 1);
    assert_eq!(answer.body["items"][0]["status"], "new");
    let errors: Vec<(&str, &str)> = answer.body["errors"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| {
            assert!(!e["message"].as_str().unwrap().is_empty());
            (e["code"].as_str().unwrap(), e["item"].as_str().unwrap())
        })
        .collect();
    assert_eq!(
        errors,
        [
            ("unsupported_schema_version", newer.as_str()),
            ("invalid_package", escape.as_str()),
            ("not_found", missing.as_str()),
            ("missing_manifest", loose.as_str()),
        ]
    );
    for (code, item) in errors {
        assert!(answer.stderr.contains(code) && answer.stderr.contains(item), "{}", answer.stderr);
    }
    // Each manifest is atomic: the good one stays, the rest left nothing behind.
    assert_eq!(ok(data.path(), &["list"])["items"].as_array().unwrap().len(), 1);

    // Without --json, items are lines on stdout and errors stay on stderr.
    let plain = invoke(data.path(), &["cheats", "validate", "--manifest", &good, "--manifest", &newer]);
    assert_eq!(plain.status.code(), Some(1));
    let stdout = String::from_utf8(plain.stdout).unwrap();
    assert!(stdout.starts_with("duplicate") && stdout.lines().count() == 1, "{stdout}");
    assert!(String::from_utf8(plain.stderr).unwrap().contains("unsupported_schema_version"));

    let unknown = cheats(data.path(), &["info", "nope"]);
    assert_eq!(unknown.code, 1);
    assert_eq!(unknown.body["errors"][0]["code"], "resource_not_found");
    assert_eq!(unknown.body["errors"][0]["item"], "nope");
    assert_eq!(invoke(data.path(), &["cheats", "frobnicate"]).status.code(), Some(2));

    let mut unversioned = table(game, "1.2");
    unversioned.as_object_mut().unwrap().remove("schemaVersion");
    let unversioned = package(packages.path(), "unversioned", unversioned, &[("Example.CT", b"ct")]);
    let answer = cheats(data.path(), &["validate", "--manifest", &unversioned]);
    assert_eq!(answer.body["errors"][0]["code"], "invalid_manifest");
}

#[test]
fn manifests_cannot_trust_run_delete_or_switch_the_default() {
    let data = TempDir::new().unwrap();
    let packages = TempDir::new().unwrap();
    let game = add_game(data.path(), "Example Game");
    let v1 = package(packages.path(), "v1", table(game, "1.2"), &[("Example.CT", b"v1")]);
    let imported = ok(data.path(), &["import", "--manifest", &v1]);
    let resource = imported["items"][0]["resourceId"].as_str().unwrap().to_owned();
    let first = imported["items"][0]["versionId"].as_str().unwrap().to_owned();

    // The player trusts and chooses version 1 on this computer.
    let trusted = {
        let mut library = Library::open(data.path()).unwrap();
        library.set_cheat_default(game, Scope::Shared, Some(&first)).unwrap();
        let copy = library.create_runtime_copy(&resource, &first).unwrap();
        let review = library.review_copy(&copy).unwrap();
        library.confirm_copy(&copy, &review.fingerprint).unwrap();
        review.fingerprint
    };

    for (name, field, value) in [
        ("trusted", "trusted", json!(true)),
        ("verified", "compatibility", json!("verified")),
        ("deleted", "deleted", json!(true)),
        ("default", "default", json!(true)),
        ("run", "run", json!(true)),
    ] {
        let mut manifest = table(game, "9.9");
        manifest[field] = value;
        let path = package(packages.path(), name, manifest, &[("Example.CT", b"claims")]);
        for args in [
            vec!["import", "--manifest", path.as_str()],
            vec!["update", resource.as_str(), "--manifest", path.as_str()],
        ] {
            let answer = cheats(data.path(), &args);
            assert_eq!(answer.code, 1, "{name}");
            assert_eq!(answer.body["items"], json!([]), "{name}");
            assert!(
                ["invalid_manifest", "invalid_package"]
                    .contains(&answer.body["errors"][0]["code"].as_str().unwrap()),
                "{name}: {}",
                answer.body
            );
        }
    }

    // A newer release becomes a candidate; the default and trust stay as they were.
    let v2 = package(packages.path(), "v2", table(game, "1.3"), &[("Example.CT", b"v2")]);
    let updated = ok(data.path(), &["update", &resource, "--manifest", &v2]);
    assert_eq!(updated["items"][0]["status"], "candidate");
    assert_eq!(updated["items"][0]["changes"], json!(["version"]));
    let second = updated["items"][0]["versionId"].as_str().unwrap().to_owned();
    assert_eq!(
        ok(data.path(), &["update", &resource, "--manifest", &v2])["items"][0]["status"],
        "duplicate"
    );

    // Translating the notes of version 1 leaves its originals and trust alone.
    let mut notes = table(game, "1.2");
    notes["features"][0]["zh"] = json!("示例选项");
    notes["instructions"] = json!("先进入游戏再激活");
    let notes = package(packages.path(), "notes", notes, &[("Example.CT", b"v1")]);
    let updated = ok(data.path(), &["update", &resource, "--manifest", &notes]);
    assert_eq!(updated["items"][0]["status"], "updated");
    assert_eq!(updated["items"][0]["versionId"], first.as_str());
    assert_eq!(updated["items"][0]["changes"], json!(["notes"]));

    // Marking the source dead is the Agent's to report; the resource and files stay.
    let dead = json!({
        "schemaVersion": 1, "name": "Example Table", "type": "link", "files": [],
        "sourceUrl": "https://example.com/table", "sourceStatus": "dead"
    });
    let dead = package(packages.path(), "dead", dead, &[]);
    let updated = ok(data.path(), &["update", &resource, "--manifest", &dead]);
    assert_eq!(updated["items"][0]["changes"], json!(["metadata"]));

    // The player edits a hotkey; resending the original manifest keeps the edit.
    {
        let mut library = Library::open(data.path()).unwrap();
        let mut features = library.cheat_versions(&resource).unwrap()[0].data.features.clone();
        features[0].hotkey = "F1".into();
        library.edit_cheat_notes(&first, "先进入游戏再激活", &features).unwrap();
    }
    let resent = ok(data.path(), &["update", &resource, "--manifest", &v1]);
    assert_eq!(resent["items"][0]["status"], "duplicate");
    assert_eq!(resent["items"][0]["ignored"], json!([]));

    // Same files: a corrected release is reported as ignored, a different feature list refused.
    let mut relabelled = table(game, "1.2.1");
    relabelled["features"] = json!([]);
    let relabelled = package(packages.path(), "relabelled", relabelled, &[("Example.CT", b"v1")]);
    let answer = ok(data.path(), &["update", &resource, "--manifest", &relabelled]);
    assert_eq!(answer["items"][0]["status"], "duplicate");
    assert_eq!(answer["items"][0]["ignored"], json!(["release"]));
    let mut more = table(game, "1.2");
    let extra = more["features"][0].clone();
    more["features"].as_array_mut().unwrap().push(extra);
    let more = package(packages.path(), "more", more, &[("Example.CT", b"v1")]);
    let answer = cheats(data.path(), &["update", &resource, "--manifest", &more]);
    assert_eq!(answer.code, 1);
    assert_eq!(answer.body["errors"][0]["code"], "rejected");
    let library = Library::open(data.path()).unwrap();
    let defaults = library.cheat_defaults(game).unwrap();
    assert_eq!(defaults.shared.as_deref(), Some(first.as_str()));
    assert_eq!(defaults.local, None);
    assert!(library.inspect_originals(&resource, &first).unwrap());
    assert!(!library.inspect_originals(&resource, &second).unwrap());
    let copy = library.create_runtime_copy(&resource, &first).unwrap();
    assert_eq!(std::fs::read(copy.directory().join("Example.CT")).unwrap(), b"v1");
    assert_eq!(library.review_copy(&copy).unwrap().fingerprint, trusted);
    drop(library);

    let info = ok(data.path(), &["info", &resource]);
    let versions = &info["items"][0]["versions"];
    assert_eq!(versions[0]["features"][0]["zh"], "示例选项");
    assert_eq!(versions[0]["sharedDefault"], true);
    assert_eq!(versions[1]["sharedDefault"], false);
    assert_eq!(info["items"][0]["sourceStatus"], "dead");

    let outdated = ok(data.path(), &["outdated"]);
    assert_eq!(outdated["items"][0]["reasons"], json!(["source_dead", "newer_candidate"]));
    assert_eq!(outdated["items"][0]["candidates"], json!([second]));
    assert_eq!(outdated["items"][0]["currentVersionId"], first.as_str());
}

#[test]
fn missing_distinguishes_uncollected_games_from_missing_files() {
    let data = TempDir::new().unwrap();
    let packages = TempDir::new().unwrap();
    let bare = add_game(data.path(), "No Cheats Yet");
    let linked = add_game(data.path(), "Linked Only");
    let link = json!({
        "schemaVersion": 1, "gameId": linked, "name": "Some page", "type": "link", "files": [],
        "sourceUrl": "https://example.com/page", "author": "Someone"
    });
    let link = package(packages.path(), "link", link, &[]);
    let text = json!({
        "schemaVersion": 1, "name": "Console codes", "type": "text", "files": [],
        "entries": [{"category": "", "name": "God", "content": "god", "usage": "控制台输入"}]
    });
    let text = package(packages.path(), "text", text, &[]);
    let imported = ok(data.path(), &["import", "--manifest", &link, "--manifest", &text]);
    assert_eq!(imported["items"][0]["versionId"], Value::Null);
    assert_eq!(imported["items"][1]["game"], Value::Null);

    // Marking a link's source does not make the same link import a second resource.
    let id = imported["items"][0]["resourceId"].as_str().unwrap().to_owned();
    let dead = json!({
        "schemaVersion": 1, "name": "Some page", "type": "link", "files": [],
        "sourceUrl": "https://example.com/page", "sourceStatus": "unreachable"
    });
    let dead = package(packages.path(), "dead", dead, &[]);
    ok(data.path(), &["update", &id, "--manifest", &dead]);
    let again = ok(data.path(), &["import", "--manifest", &link]);
    assert_eq!(again["items"][0]["status"], "duplicate");
    assert_eq!(again["items"][0]["resourceId"], id.as_str());

    let missing = ok(data.path(), &["missing"]);
    let items = missing["items"].as_array().unwrap();
    assert_eq!(items.len(), 3, "{missing}");
    assert_eq!(items[0]["reasons"], json!(["uncollected"]));
    assert_eq!(items[0]["game"]["id"], bare);
    assert_eq!(items[1]["reasons"], json!(["missing_files"]));
    assert_eq!(items[1]["game"]["id"], linked);
    assert_eq!(items[1]["missingFields"], json!([]));
    assert_eq!(items[2]["reasons"], json!(["missing_fields"]));
    assert_eq!(items[2]["missingFields"], json!(["game", "author", "sourceUrl", "release"]));
    assert_eq!(items[2]["availability"], "complete");
}

#[test]
fn a_same_named_game_is_never_matched_silently() {
    let data = TempDir::new().unwrap();
    let packages = TempDir::new().unwrap();
    let game = add_game(data.path(), "Example Game");
    let mut hinted = table(game, "1.2");
    hinted.as_object_mut().unwrap().remove("gameId");
    let path = package(packages.path(), "hinted", hinted.clone(), &[("Example.CT", b"ct")]);

    for command in ["validate", "import"] {
        let answer = ok(data.path(), &[command, "--manifest", &path]);
        assert_eq!(answer["items"][0]["status"], "needs_match");
        assert_eq!(answer["items"][0]["matches"], json!([{"id": game, "title": "Example Game", "archived": false}]));
    }
    assert_eq!(ok(data.path(), &["list"])["items"], json!([]));

    // A game the library does not have is kept as an unlinked resource.
    hinted["game"]["name"] = json!("Another Game");
    let other = package(packages.path(), "other", hinted, &[("Example.CT", b"ct")]);
    let answer = ok(data.path(), &["import", "--manifest", &other]);
    assert_eq!(answer["items"][0]["status"], "new");
    assert_eq!(answer["items"][0]["game"], Value::Null);
}

#[test]
fn exported_packages_import_offline_and_the_output_is_never_overwritten() {
    let data = TempDir::new().unwrap();
    let other = TempDir::new().unwrap();
    let packages = TempDir::new().unwrap();
    let game = add_game(data.path(), "Example Game");
    let path = package(
        packages.path(),
        "trainer",
        json!({
            "schemaVersion": 1, "gameId": game, "name": "Example Trainer", "type": "trainer",
            "files": ["Trainer.exe", "data/config.ini"], "entry": "Trainer.exe", "author": "Example Author"
        }),
        &[("Trainer.exe", b"MZ not run"), ("data/config.ini", b"[x]")],
    );
    let imported = ok(data.path(), &["import", "--manifest", &path]);
    let resource = imported["items"][0]["resourceId"].as_str().unwrap().to_owned();
    let version = imported["items"][0]["versionId"].as_str().unwrap().to_owned();

    let out = packages.path().join("exported");
    let exported = ok(data.path(), &["export", &resource, "--output", out.to_str().unwrap()]);
    assert_eq!(exported["items"][0]["status"], "exported");
    assert_eq!(exported["items"][0]["versionId"], version.as_str());
    assert_eq!(std::fs::read(out.join("data/config.ini")).unwrap(), b"[x]");
    let manifest: Value = serde_json::from_slice(&std::fs::read(out.join("manifest.json")).unwrap()).unwrap();
    assert_eq!(manifest["compatibility"], "unverified");
    assert!(manifest.get("gameId").is_none());

    let again = cheats(data.path(), &["export", &resource, "--output", out.to_str().unwrap()]);
    assert_eq!(again.code, 1);
    assert_eq!(again.body["errors"][0]["code"], "output_exists");
    assert_eq!(std::fs::read(out.join("Trainer.exe")).unwrap(), b"MZ not run");

    let reimported = ok(other.path(), &["import", "--manifest", out.to_str().unwrap()]);
    assert_eq!(reimported["items"][0]["status"], "new");
    let copy = reimported["items"][0]["resourceId"].as_str().unwrap();
    let info = ok(other.path(), &["info", copy]);
    assert_eq!(info["items"][0]["versions"][0]["files"], json!(["Trainer.exe", "data/config.ini"]));
}

#[test]
fn migration_exports_of_a_game_or_the_library_import_offline_with_their_history() {
    let data = TempDir::new().unwrap();
    let clean = TempDir::new().unwrap();
    let packages = TempDir::new().unwrap();
    let game = add_game(data.path(), "示例游戏");
    let first = package(packages.path(), "v1", table(game, "1.0"), &[("Example.CT", b"one")]);
    let imported = ok(data.path(), &["import", "--manifest", &first]);
    let resource = imported["items"][0]["resourceId"].as_str().unwrap().to_owned();
    let mut second = table(game, "2.0");
    second["resourceId"] = json!(resource);
    let second = package(packages.path(), "v2", second, &[("Example.CT", b"two")]);
    ok(data.path(), &["import", "--manifest", &second]);

    let by_game = packages.path().join("按游戏");
    let exported = ok(data.path(), &[
        "export", "--game", &game.to_string(), "--output", by_game.to_str().unwrap(),
    ]);
    assert_eq!(exported["items"][0]["status"], "exported");
    assert_eq!(exported["items"][0]["versions"], 2);
    assert!(by_game.join("README.md").is_file());

    let checked = ok(clean.path(), &["validate", "--manifest", by_game.to_str().unwrap()]);
    assert_eq!(checked["items"][0]["status"], "new");
    assert_eq!(ok(clean.path(), &["list"])["items"], json!([]));
    let migrated = ok(clean.path(), &["import", "--manifest", by_game.to_str().unwrap()]);
    let items = migrated["items"].as_array().unwrap();
    assert_eq!(items[0]["resourceId"], resource.as_str());
    assert_eq!(items[0]["addedVersions"], 2);
    assert_eq!(items[1]["status"], "game_created");
    assert_eq!(items[1]["game"]["title"], "示例游戏");
    let info = ok(clean.path(), &["info", &resource]);
    assert_eq!(info["items"][0]["versions"].as_array().unwrap().len(), 2);
    let again = ok(clean.path(), &["import", "--manifest", by_game.to_str().unwrap()]);
    assert_eq!(again["items"][0]["status"], "duplicate");

    let all = packages.path().join("全库");
    ok(data.path(), &["export", "--all", "--output", all.to_str().unwrap()]);
    let history = packages.path().join("单资源");
    ok(data.path(), &["export", &resource, "--history", "--output", history.to_str().unwrap()]);
    for dir in [&all, &history] {
        let other = TempDir::new().unwrap();
        let migrated = ok(other.path(), &["import", "--manifest", dir.to_str().unwrap()]);
        assert_eq!(migrated["items"][0]["status"], "new");
    }

    let missing = cheats(data.path(), &["export", "--game", "999", "--output",
        packages.path().join("none").to_str().unwrap()]);
    assert_eq!(missing.code, 1);
    assert_eq!(missing.body["errors"][0]["code"], "game_not_found");
    let exists = cheats(data.path(), &["export", "--all", "--output", all.to_str().unwrap()]);
    assert_eq!(exists.body["errors"][0]["code"], "output_exists");

    std::fs::write(
        all.join("cheats-export.json"),
        std::fs::read_to_string(all.join("cheats-export.json")).unwrap()
            .replacen("\"schemaVersion\": 1", "\"schemaVersion\": 9", 1),
    ).unwrap();
    let other = TempDir::new().unwrap();
    let rejected = cheats(other.path(), &["import", "--manifest", all.to_str().unwrap()]);
    assert_eq!(rejected.code, 1);
    assert_eq!(rejected.body["errors"][0]["code"], "unsupported_schema_version");
}

/// The command template for the fake Agent, which copies `package` into its run directory and
/// exits with `FAKE_AGENT_EXIT` (default 0). The package is passed as a file so parallel tests
/// never share process state; it is written outside the library directory.
fn fake_agent(root: &Path, package: &str) -> String {
    let file = root.join("package.json");
    std::fs::write(&file, package).unwrap();
    format!("\"{FAKE_AGENT}\" --manifest \"{}\"", file.display())
}

/// A `link`-type manifest for `game`, the smallest package validation accepts.
fn link_manifest(game: i64) -> String {
    json!({
        "schemaVersion": 1,
        "gameId": game,
        "game": {"name": "Example Game"},
        "name": "Example Link",
        "type": "link",
        "files": [],
        "sourceUrl": "https://example.com/table",
    })
    .to_string()
}

#[test]
fn a_run_reports_the_package_it_validated_and_writes_nothing_to_the_library() {
    let _serial = serial();
    let data = TempDir::new().unwrap();
    let packages = TempDir::new().unwrap();
    let game = add_game(data.path(), "Example Game");
    let manifest = link_manifest(game);
    let command = fake_agent(packages.path(), &manifest);
    let before = files_snapshot(data.path());

    let answer = cheats(data.path(), &["run", "--game", &game.to_string(), "--command", &command]);
    assert_eq!(answer.code, 0, "{} {}", answer.body, answer.stderr);
    assert_eq!(answer.stderr, "");
    let item = &answer.body["items"][0];
    assert_eq!(item["template"], "find-game-cheats");
    assert_eq!(item["game"]["id"], game);
    assert_eq!(item["status"], "succeeded");
    assert_eq!(item["exitCode"], 0);
    assert!(item["durationMs"].as_u64().is_some(), "{item}");
    let run_dir = PathBuf::from(item["runDir"].as_str().unwrap());
    assert!(run_dir.starts_with(data.path().join("agent-runs")), "{run_dir:?}");
    assert_eq!(PathBuf::from(item["logPath"].as_str().unwrap()), run_dir.join("agent.log"));
    let manifest_path = PathBuf::from(item["manifestPath"].as_str().unwrap());
    assert_eq!(manifest_path, run_dir.join("manifest.json"));
    // The validation result, shaped as `cheats validate` reports it.
    let validation = &item["validation"];
    assert_eq!(validation["schemaVersion"], 1);
    assert_eq!(validation["items"][0]["status"], "new");
    assert_eq!(validation["errors"], json!([]));
    assert!(run_dir.join("prompt.md").is_file());
    assert!(run_dir.join("agent.log").is_file());

    // `--command` is for this run only.
    assert!(!data.path().join("agent.json").exists());
    // A run never imports: the library is exactly as it was.
    assert_eq!(ok(data.path(), &["list"])["items"], json!([]));
    assert_eq!(files_snapshot(data.path()), before, "a run must not write the library");
}

/// Only one run may exist on this device at a time, so tests that start one take this in turn.
fn serial() -> std::sync::MutexGuard<'static, ()> {
    static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    LOCK.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

#[test]
fn only_the_single_game_template_can_be_run() {
    let _serial = serial();
    let data = TempDir::new().unwrap();
    let packages = TempDir::new().unwrap();
    let game = add_game(data.path(), "Example Game");
    let command = fake_agent(packages.path(), &link_manifest(game));

    for template in ["find-missing-cheats", "update-game-cheats", "translate-game-cheats"] {
        let answer = cheats(
            data.path(),
            &["run", "--template", template, "--game", &game.to_string(), "--command", &command],
        );
        assert_eq!(answer.code, 1, "{template}");
        assert_eq!(answer.body["items"], json!([]), "{template}");
        assert_eq!(answer.body["errors"][0]["code"], "unsupported_template", "{template}");
        assert!(
            answer.body["errors"][0]["message"].as_str().unwrap().contains(template),
            "{template}: {}", answer.body["errors"][0]
        );
    }
    let unknown = cheats(
        data.path(),
        &["run", "--template", "nope", "--game", &game.to_string(), "--command", &command],
    );
    assert_eq!(unknown.code, 1);
    assert_eq!(unknown.body["errors"][0]["code"], "unknown_template");
    // A refused template starts nothing.
    assert!(!data.path().join("agent-runs").exists());
}

#[test]
fn a_run_past_its_timeout_reports_timeout_and_keeps_the_log() {
    let _serial = serial();
    let data = TempDir::new().unwrap();
    let game = add_game(data.path(), "Example Game");
    // The Agent that never finishes proves the whole tree is ended, and says so.
    let command = format!("\"{FAKE_AGENT}\" --mode sleep");
    let answer = cheats(
        data.path(),
        &[
            "run",
            "--game",
            &game.to_string(),
            "--command",
            &command,
            "--timeout",
            "0.01",
        ],
    );
    assert_eq!(answer.code, 1, "{} {}", answer.body, answer.stderr);
    let item = &answer.body["items"][0];
    assert_eq!(item["status"], "timeout");
    assert_eq!(item["exitCode"], 1460);
    assert_eq!(item["manifestPath"], Value::Null);
    assert!(item["durationMs"].as_u64().unwrap() >= 500, "{item}");
    let log = std::fs::read_to_string(item["logPath"].as_str().unwrap()).unwrap();
    assert!(log.contains("运行超时"), "{log}");
}

#[test]
fn a_nonzero_exit_is_a_failure_with_its_code_and_no_package() {
    let _serial = serial();
    let data = TempDir::new().unwrap();
    let packages = TempDir::new().unwrap();
    let game = add_game(data.path(), "Example Game");
    let command = fake_agent(packages.path(), &link_manifest(game));
    let answer = run_with_env(
        data.path(),
        &["run", "--game", &game.to_string(), "--command", &command],
        &[("FAKE_AGENT_EXIT", "3")],
    );
    assert_eq!(answer.code, 1, "{} {}", answer.body, answer.stderr);
    let item = &answer.body["items"][0];
    assert_eq!(item["status"], "failed");
    assert_eq!(item["exitCode"], 3);
    // The Agent died before printing, so it left no package to validate.
    assert_eq!(answer.body["errors"][0]["code"], "agent_failed");
    assert!(answer.stderr.contains("agent_failed"), "{}", answer.stderr);
}

#[test]
fn no_package_at_all_is_reported_as_no_manifest_and_imports_nothing() {
    let _serial = serial();
    let data = TempDir::new().unwrap();
    let game = add_game(data.path(), "Example Game");
    let command = format!("\"{FAKE_AGENT}\" -");
    let before = files_snapshot(data.path());
    let answer = cheats(data.path(), &["run", "--game", &game.to_string(), "--command", &command]);
    assert_eq!(answer.code, 1, "{} {}", answer.body, answer.stderr);
    let item = &answer.body["items"][0];
    assert_eq!(item["status"], "no_manifest");
    assert_eq!(item["exitCode"], 0, "the Agent itself finished");
    assert_eq!(item["manifestPath"], Value::Null);
    assert_eq!(answer.body["errors"][0]["code"], "no_manifest");
    assert!(item["validation"].is_null(), "{item}");
    assert_eq!(ok(data.path(), &["list"])["items"], json!([]));
    assert_eq!(files_snapshot(data.path()), before);
}

#[test]
fn more_than_one_package_is_refused_rather_than_guessed() {
    let _serial = serial();
    let data = TempDir::new().unwrap();
    let packages = TempDir::new().unwrap();
    let game = add_game(data.path(), "Example Game");
    let file = packages.path().join("package.json");
    std::fs::write(&file, link_manifest(game)).unwrap();
    let command = format!("\"{FAKE_AGENT}\" --mode two-manifests --manifest \"{}\"", file.display());
    let answer = cheats(data.path(), &["run", "--game", &game.to_string(), "--command", &command]);
    assert_eq!(answer.code, 1, "{} {}", answer.body, answer.stderr);
    assert_eq!(answer.body["items"][0]["status"], "ambiguous_manifest");
    assert_eq!(answer.body["errors"][0]["code"], "ambiguous_manifest");
    assert_eq!(ok(data.path(), &["list"])["items"], json!([]), "nothing is imported");
}

#[test]
fn an_invalid_package_is_reported_and_still_not_imported() {
    let _serial = serial();
    let data = TempDir::new().unwrap();
    let packages = TempDir::new().unwrap();
    let game = add_game(data.path(), "Example Game");
    let mut bad: Value = serde_json::from_str(&link_manifest(game)).unwrap();
    bad["trusted"] = json!(true);
    let command = fake_agent(packages.path(), &bad.to_string());
    let answer = cheats(data.path(), &["run", "--game", &game.to_string(), "--command", &command]);
    // The run itself finished; the package it left failed validation, so the command fails too.
    assert_eq!(answer.code, 1, "{} {}", answer.body, answer.stderr);
    assert_eq!(answer.body["items"][0]["status"], "succeeded");
    let validation = &answer.body["items"][0]["validation"];
    assert_eq!(validation["items"], json!([]));
    assert_eq!(validation["errors"][0]["code"], "invalid_manifest");
    assert!(
        validation["errors"][0]["message"].as_str().unwrap().contains("trusted"),
        "{}",
        validation["errors"][0]
    );
    assert_eq!(ok(data.path(), &["list"])["items"], json!([]));
}

#[test]
fn a_missing_agent_executable_fails_without_a_package() {
    let _serial = serial();
    let data = TempDir::new().unwrap();
    let game = add_game(data.path(), "Example Game");
    let command = format!("\"{}\" -", data.path().join("no-such-agent.exe").display());
    let answer = cheats(data.path(), &["run", "--game", &game.to_string(), "--command", &command]);
    assert_eq!(answer.code, 1, "{} {}", answer.body, answer.stderr);
    let item = &answer.body["items"][0];
    assert_eq!(item["status"], "failed");
    assert_eq!(item["exitCode"], Value::Null);
    assert_eq!(answer.body["errors"][0]["code"], "agent_not_started");
    let log = std::fs::read_to_string(item["logPath"].as_str().unwrap()).unwrap();
    assert!(log.contains("无法启动 Agent"), "{log}");
}

#[test]
fn ctrl_c_cancels_the_run_and_reports_it_cancelled() {
    use std::os::windows::process::CommandExt;
    use std::time::{Duration, Instant};
    use windows_sys::Win32::System::Console::{CTRL_BREAK_EVENT, GenerateConsoleCtrlEvent};
    use windows_sys::Win32::System::Threading::CREATE_NEW_PROCESS_GROUP;

    let _serial = serial();
    let data = TempDir::new().unwrap();
    let game = add_game(data.path(), "Example Game");
    let command = format!("\"{FAKE_AGENT}\" --mode tree");
    let child = Command::new(CLI)
        .env("GAME_LAUNCHER_DATA_DIR", data.path())
        .args(["cheats", "run", "--game", &game.to_string(), "--command", &command, "--json"])
        .creation_flags(CREATE_NEW_PROCESS_GROUP)
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    // Wait until the Agent's tree is running, then send Ctrl+Break to the launcher's group.
    let runs = data.path().join("agent-runs");
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let started = std::fs::read_dir(&runs).into_iter().flatten().flatten().any(|run| {
            std::fs::read_dir(run.path())
                .into_iter()
                .flatten()
                .flatten()
                .filter(|e| e.file_name().to_string_lossy().starts_with("pid-"))
                .count()
                >= 2
        });
        if started {
            break;
        }
        assert!(Instant::now() < deadline, "the Agent's tree never started");
        std::thread::sleep(Duration::from_millis(50));
    }
    // SAFETY: the group exists for as long as the child is running.
    unsafe { GenerateConsoleCtrlEvent(CTRL_BREAK_EVENT, child.id()) };
    let output = child.wait_with_output().unwrap();
    let stdout = String::from_utf8(output.stdout).unwrap();
    let body: Value = serde_json::from_str(stdout.trim()).unwrap_or_else(|e| panic!("{e}: {stdout}"));
    assert_eq!(output.status.code(), Some(1), "{stdout}");
    assert_eq!(body["items"][0]["status"], "cancelled", "{body}");
    assert_eq!(body["errors"][0]["code"], "cancelled");
    let log = std::fs::read_to_string(body["items"][0]["logPath"].as_str().unwrap()).unwrap();
    assert!(log.contains("已取消"), "{log}");
}

#[test]
fn plain_output_prints_a_summary_line_and_the_log_tail() {
    let _serial = serial();
    let data = TempDir::new().unwrap();
    let packages = TempDir::new().unwrap();
    let game = add_game(data.path(), "Example Game");
    let command = fake_agent(packages.path(), &link_manifest(game));
    let output = invoke(
        data.path(),
        &["cheats", "run", "--game", &game.to_string(), "--command", &command],
    );
    let stdout = String::from_utf8(output.stdout).unwrap();
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert_eq!(output.status.code(), Some(0), "{stdout} {stderr}");
    let lines: Vec<&str> = stdout.lines().collect();
    let first = lines[0];
    assert!(first.starts_with("succeeded"), "{first}");
    assert!(first.contains("《Example Game》#"), "{first}");
    assert!(first.contains("返回码 0"), "{first}");
    assert!(first.contains("日志 "), "{first}");
    // The Agent's own output and the launcher's closing note are in the log tail.
    assert!(stdout.contains("stderr: fake agent"), "{stdout}");
    assert!(stdout.contains("[启动器] 运行成功"), "{stdout}");
    assert!(lines.len() <= 21, "one summary line and at most twenty log lines: {stdout}");
    assert_eq!(stderr, "", "{stderr}");
}

#[test]
fn without_command_the_saved_template_in_agent_json_is_used() {
    let _serial = serial();
    let data = TempDir::new().unwrap();
    let packages = TempDir::new().unwrap();
    let game = add_game(data.path(), "Example Game");
    std::fs::write(
        data.path().join("agent.json"),
        json!({"command": fake_agent(packages.path(), &link_manifest(game))}).to_string(),
    )
    .unwrap();
    let answer = cheats(data.path(), &["run", "--game", &game.to_string()]);
    assert_eq!(answer.code, 0, "{} {}", answer.body, answer.stderr);
    assert_eq!(answer.body["items"][0]["status"], "succeeded");
    // The saved template is left exactly as the player wrote it.
    assert_eq!(
        std::fs::read_to_string(data.path().join("agent.json")).unwrap(),
        json!({"command": fake_agent(packages.path(), &link_manifest(game))}).to_string(),
    );
}

#[test]
fn the_prompt_file_carries_the_headless_section_and_library_location() {
    let _serial = serial();
    let data = TempDir::new().unwrap();
    let packages = TempDir::new().unwrap();
    let game = add_game(data.path(), "Example Game");
    let command = fake_agent(packages.path(), &link_manifest(game));
    let answer = cheats(data.path(), &["run", "--game", &game.to_string(), "--command", &command]);
    assert_eq!(answer.code, 0, "{} {}", answer.body, answer.stderr);
    let run_dir = PathBuf::from(answer.body["items"][0]["runDir"].as_str().unwrap());
    let prompt = std::fs::read_to_string(run_dir.join("prompt.md")).unwrap();
    assert!(prompt.contains("## 代跑模式"), "{prompt}");
    assert!(prompt.contains("以本节为准"), "{prompt}");
    assert!(prompt.contains(&run_dir.join("manifest.json").display().to_string()), "{prompt}");
    assert!(prompt.contains(&data.path().display().to_string()), "{prompt}");
    // The filled game name from the library is in the prompt, as the copied one would be.
    assert!(prompt.contains("Example Game"), "{prompt}");
}

#[test]
fn a_second_run_is_refused_while_the_first_is_still_going() {
    use std::os::windows::process::CommandExt;
    use std::time::{Duration, Instant};
    use windows_sys::Win32::System::Console::{CTRL_BREAK_EVENT, GenerateConsoleCtrlEvent};
    use windows_sys::Win32::System::Threading::CREATE_NEW_PROCESS_GROUP;

    let _serial = serial();
    let data = TempDir::new().unwrap();
    let game = add_game(data.path(), "Example Game");
    let command = format!("\"{FAKE_AGENT}\" --mode sleep");
    let first = Command::new(CLI)
        .env("GAME_LAUNCHER_DATA_DIR", data.path())
        .args(["cheats", "run", "--game", &game.to_string(), "--command", &command, "--json"])
        .creation_flags(CREATE_NEW_PROCESS_GROUP)
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let runs = data.path().join("agent-runs");
    let deadline = Instant::now() + Duration::from_secs(10);
    while !runs.join("active.json").is_file() {
        assert!(Instant::now() < deadline, "the first run never took the lock");
        std::thread::sleep(Duration::from_millis(50));
    }
    let second = cheats(data.path(), &["run", "--game", &game.to_string(), "--command", &command]);
    // SAFETY: the group exists for as long as the first launcher is running.
    unsafe { GenerateConsoleCtrlEvent(CTRL_BREAK_EVENT, first.id()) };
    let out = first.wait_with_output().unwrap();
    assert_eq!(String::from_utf8(out.stdout.clone()).unwrap().is_empty(), false, "first run reported");

    assert_eq!(second.code, 1, "{} {}", second.body, second.stderr);
    assert_eq!(second.body["errors"][0]["code"], "busy");
    assert_eq!(second.body["items"], json!([]));
    let message = second.body["errors"][0]["message"].as_str().unwrap();
    assert!(message.contains("另一个代跑正在进行"), "{message}");
    // Only the first run's directory exists; the refused one made none.
    let dirs = std::fs::read_dir(&runs)
        .unwrap()
        .flatten()
        .filter(|e| e.path().is_dir())
        .count();
    assert_eq!(dirs, 1);
}
