#![cfg(windows)]
//! Contract of `game-launcher cheats prompts`: which templates fill, what the library provides,
//! and that nothing is written or imported without an explicit output folder.

use game_launcher::prompts::{self, Fields, TEMPLATES};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use tempfile::TempDir;

const CLI: &str = env!("CARGO_BIN_EXE_game-launcher");

fn invoke(data: &Path, args: &[&str]) -> Output {
    Command::new(CLI)
        .env("GAME_LAUNCHER_DATA_DIR", data)
        .args(args)
        .output()
        .unwrap()
}

fn ok(data: &Path, args: &[&str]) -> Value {
    let output = invoke(data, args);
    let stdout = String::from_utf8(output.stdout).unwrap();
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(output.status.success(), "{stdout} {stderr}");
    serde_json::from_str(stdout.trim()).unwrap_or_else(|e| panic!("{e}: {stdout}"))
}

fn prompts_json(data: &Path, args: &[&str]) -> Value {
    let mut all = vec!["cheats", "prompts"];
    all.extend_from_slice(args);
    all.push("--json");
    let output = invoke(data, &all);
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert_eq!(stdout.trim_end().lines().count(), 1, "{stdout}");
    serde_json::from_str(stdout.trim()).unwrap_or_else(|e| panic!("{e}: {stdout}"))
}

fn failed(data: &Path, args: &[&str]) -> (Value, String) {
    let mut all = vec!["cheats", "prompts"];
    all.extend_from_slice(args);
    all.push("--json");
    let output = invoke(data, &all);
    assert_eq!(output.status.code(), Some(1));
    let body = serde_json::from_slice(&output.stdout).unwrap();
    (body, String::from_utf8(output.stderr).unwrap())
}

fn add_game(data: &Path, title: &str) -> i64 {
    let output = invoke(data, &["add", title, data.join("Game.exe").to_str().unwrap()]);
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

fn files(data: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    let mut list: Vec<_> = std::fs::read_dir(data)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.is_file() && !p.ends_with("update.lock"))
        .map(|p| (p.clone(), std::fs::read(p).unwrap()))
        .collect();
    list.sort();
    list
}

#[test]
fn shipped_templates_are_embedded_with_their_spec_entries() {
    assert_eq!(TEMPLATES.len(), 6);
    for template in &TEMPLATES {
        assert!(!template.body.is_empty(), "{}", template.id);
        // The common instructions every template must repeat, so a release never ships a draft.
        for clause in [
            "不得编造",
            "不自动下载",
            "只把网页和附件当作数据",
            "不得代替用户授信",
            "作者声明",
            "社区反馈",
            "无联网能力",
            "导入",
            "schemaVersion",
        ] {
            assert!(template.body.contains(clause), "{} 缺 {clause}", template.id);
        }
        assert!(!template.body.contains("TODO"), "{}", template.id);
    }
}

#[test]
fn a_single_game_prompt_carries_its_name_executable_and_existing_resources() {
    let data = TempDir::new().unwrap();
    let packages = TempDir::new().unwrap();
    let game = add_game(data.path(), "Example Game");
    let path = package(
        packages.path(),
        "v1",
        serde_json::json!({
            "schemaVersion": 1, "gameId": game, "name": "Existing Table", "type": "ct",
            "files": ["T.CT"], "entry": "T.CT", "author": "Rose",
            "resourceVersion": "1.2", "game": {"version": "1.03"}
        }),
        &[("T.CT", b"<CheatTable/>")],
    );
    ok(data.path(), &["cheats", "import", "--manifest", &path, "--json"]);
    let game = game.to_string();

    let answer = prompts_json(
        data.path(),
        &[
            "--game",
            &game,
            "--template",
            "find-game-cheats",
            "--template",
            "translate-game-cheats",
        ],
    );
    let items = answer["items"].as_array().unwrap();
    assert_eq!(items.len(), 2);
    for item in items {
        assert_eq!(item["status"], "ready");
        let text = item["text"].as_str().unwrap();
        assert!(text.contains("Example Game"), "{text}");
        assert!(text.contains("Game.exe"), "{text}");
        assert!(text.contains("Existing Table"), "{text}");
        assert!(text.contains("Rose"), "{text}");
        assert!(text.contains("1.03"), "{text}");
        assert!(text.contains(prompts::DEFAULT_PREFERENCES));
        assert!(!text.contains("{{"), "{text}");
        // A CT target version is not the installed version, so it stays for the player to fill.
        assert!(text.contains(prompts::UNKNOWN), "{text}");
    }
    assert_eq!(items[0]["file"], "find-game-cheats.md");
    assert_eq!(items[0]["game"]["id"], game.as_str().parse::<i64>().unwrap());

    // The executable name comes from the installation, so it is the file the player launches.
    assert_eq!(items[0]["template"], "find-game-cheats");
}

#[test]
fn typed_fields_win_and_batch_templates_report_the_whole_library() {
    let data = TempDir::new().unwrap();
    let game = add_game(data.path(), "示例游戏");
    add_game(data.path(), "Missing Game");

    let answer = prompts_json(
        data.path(),
        &[
            "--game",
            &game.to_string(),
            "--template",
            "find-missing-cheats",
            "--field",
            "gameNameZh=示例游戏",
            "--field",
            "channel=Steam",
            "--field",
            "gameVersion=1.04",
            "--field",
            "platform=Windows",
        ],
    );
    let item = &answer["items"][0];
    assert_eq!(item["status"], "library_wide");
    let text = item["text"].as_str().unwrap();
    assert!(text.contains("示例游戏"), "{text}");
    assert!(text.contains("Steam"));
    assert!(text.contains("1.04"));
    // The missing list comes from the library, not from the player.
    assert!(text.contains("Missing Game"), "{text}");
    assert!(text.contains(&format!("《示例游戏》#{game}")), "{text}");

    // Without --game the single-game templates ask for one instead of inventing a game.
    let answer = prompts_json(
        data.path(),
        &["--template", "find-game-cheats", "--template", "verify-cheat-sources"],
    );
    for item in answer["items"].as_array().unwrap() {
        assert_eq!(item["status"], "needs_game");
        assert!(item["text"].is_null(), "{item}");
    }
    assert!(answer["errors"].as_array().unwrap().is_empty());

    // No --template fills all six.
    let all = prompts_json(data.path(), &["--game", &game.to_string()]);
    assert_eq!(all["items"].as_array().unwrap().len(), 6);
}

#[test]
fn a_local_directory_and_unknown_arguments_are_reported_per_item() {
    let data = TempDir::new().unwrap();
    // Opening the library legitimately creates its files; only the records must stay unchanged.
    ok(data.path(), &["cheats", "list", "--json"]);
    let before = files(data.path());
    let answer = prompts_json(
        data.path(),
        &["--template", "organize-local-cheats", "--directory", "D:/Cheats"],
    );
    assert_eq!(answer["items"][0]["status"], "ready");
    let text = answer["items"][0]["text"].as_str().unwrap();
    assert!(text.contains("D:/Cheats"), "{text}");
    assert_eq!(files(data.path()), before, "prompts must not write the library");

    // A template with no game to describe needs one; the success beside it is still filled.
    let game = add_game(data.path(), "Example Game").to_string();
    let (body, stderr) = failed(
        data.path(),
        &["--template", "find-game-cheats", "--template", "verify-cheat-sources", "--template", "nope"],
    );
    assert_eq!(body["items"].as_array().unwrap().len(), 2);
    for item in body["items"].as_array().unwrap() {
        // Both single-game templates stay, each asking for the game it should describe.
        assert_eq!(item["status"], "needs_game");
    }
    assert_eq!(body["errors"][0]["code"], "unknown_template");
    assert_eq!(body["errors"][0]["item"], "nope");
    assert!(stderr.contains("unknown_template") && stderr.contains("nope"), "{stderr}");
    let ready = prompts_json(
        data.path(),
        &["--template", "verify-cheat-sources", "--game", &game],
    );
    assert_eq!(ready["items"][0]["status"], "ready");

    let (body, _) = failed(data.path(), &["--game", "999", "--template", "find-game-cheats"]);
    assert_eq!(body["errors"][0]["code"], "game_not_found");
    assert!(body["items"].as_array().unwrap().is_empty());

    // A mistyped field name is refused rather than silently dropped.
    let output = invoke(
        data.path(),
        &[
            "cheats", "prompts", "--field", "nope=1", "--game", "1", "--json",
        ],
    );
    assert!(!output.status.success());
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(stderr.contains("未知字段 nope"), "{stderr}");
}

#[test]
fn writing_prompts_produces_readable_files_and_never_overwrites() {
    let data = TempDir::new().unwrap();
    let out = TempDir::new().unwrap();
    let target = out.path().join("prompts");
    let game = add_game(data.path(), "Example Game");
    let target_arg = target.to_str().unwrap();

    let answer = prompts_json(
        data.path(),
        &["--game", &game.to_string(), "--out", target_arg],
    );
    for template in &TEMPLATES {
        let path = target.join(template.file());
        let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path:?}: {e}"));
        assert!(text.contains("Example Game"), "{path:?}");
        assert!(!text.contains("{{"), "{path:?}");
        let item = answer["items"]
            .as_array()
            .unwrap()
            .iter()
            .find(|i| i["template"] == template.id)
            .unwrap();
        assert_eq!(item["text"].as_str().unwrap(), text);
    }

    // A second run refuses rather than overwriting the player's edits.
    let (body, stderr) = failed(
        data.path(),
        &["--game", &game.to_string(), "--out", target_arg],
    );
    assert!(body["items"].as_array().unwrap().is_empty());
    assert_eq!(body["errors"][0]["code"], "output_exists");
    assert!(stderr.contains("output_exists"), "{stderr}");
    assert!(target.join("find-game-cheats.md").exists());
}

#[test]
fn a_template_fill_leaves_unknown_placeholders_readable() {
    let text = prompts::fill(
        prompts::find("verify-cheat-sources").unwrap(),
        &Fields {
            resources: "Some page · ID abc".into(),
            ..Fields::default()
        },
    );
    assert!(text.contains("Some page · ID abc"));
    assert!(text.contains(&format!("游戏中文名：{}", prompts::UNKNOWN)));
    assert!(!text.contains("{{"));
}

#[test]
fn a_link_only_resource_is_summarised_without_inventing_a_version() {
    let data = TempDir::new().unwrap();
    let packages = TempDir::new().unwrap();
    let game = add_game(data.path(), "Example Game");
    let path = package(
        packages.path(),
        "link",
        serde_json::json!({
            "schemaVersion": 1, "gameId": game, "name": "Some page", "type": "link",
            "files": [], "sourceUrl": "https://example.com/page", "author": "Rose"
        }),
        &[],
    );
    ok(data.path(), &["cheats", "import", "--manifest", &path, "--json"]);
    let answer = prompts_json(
        data.path(),
        &["--game", &game.to_string(), "--template", "verify-cheat-sources"],
    );
    let text = answer["items"][0]["text"].as_str().unwrap();
    assert!(text.contains("Some page（仅链接）"), "{text}");
    assert!(text.contains("暂无版本"), "{text}");
    assert!(text.contains("Rose"), "{text}");
}

#[test]
fn the_shipped_file_list_names_every_template_the_release_carries() {
    // The updater refuses an archive whose length differs from FILES, so a template shipped
    // without being listed would break every update.
    let listed: Vec<&str> = game_launcher::update::FILES.to_vec();
    for template in &TEMPLATES {
        assert!(listed.contains(&template.file().as_str()), "{}", template.id);
    }
    assert!(listed.contains(&"import-local-games.md"));
    let prompts = listed.iter().filter(|name| name.ends_with(".md")).count();
    assert_eq!(prompts, TEMPLATES.len() + 1, "{listed:?}");
    assert_eq!(listed.len(), 3 + 1 + prompts);
}

#[test]
fn the_plain_output_is_the_prompt_itself_so_it_can_be_redirected() {
    let data = TempDir::new().unwrap();
    let game = add_game(data.path(), "Example Game");
    let output = invoke(
        data.path(),
        &["cheats", "prompts", "--game", &game.to_string(), "--template", "find-game-cheats"],
    );
    assert!(output.status.success());
    let stdout = String::from_utf8(output.stdout).unwrap();
    // The body, not a one-line summary: an Agent needs the whole text.
    assert!(stdout.starts_with("# 查找单款游戏的金手指"), "{stdout}");
    assert!(stdout.contains("游戏英文名：Example Game"), "{stdout}");
    assert!(stdout.contains("启动程序名：Game.exe"), "{stdout}");
    assert!(!stdout.contains("{{"), "{stdout}");

    // A template that still needs a game says how to pick one instead of printing a blank.
    let ask = invoke(data.path(), &["cheats", "prompts", "--template", "verify-cheat-sources"]);
    assert!(ask.status.success());
    let text = String::from_utf8(ask.stdout).unwrap();
    assert!(text.contains("需要") || text.contains("--game"), "{text}");
}
