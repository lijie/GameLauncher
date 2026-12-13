#![cfg(windows)]
use serde_json::{Value, json};

#[test]
fn failed_install_rolls_back_entry_and_continues() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    let bad = dir.join("bad.exe");
    let good = dir.join("good.exe");
    fs::write(&bad, []).unwrap();
    fs::write(&good, []).unwrap();
    drop(game_launcher::Library::open(dir).unwrap());
    let db = rusqlite::Connection::open(dir.join("library.sqlite3")).unwrap();
    db.execute_batch(
        "CREATE TRIGGER simulate_install_error BEFORE INSERT ON installations
         WHEN new.executable LIKE '%bad.exe'
         BEGIN SELECT RAISE(ABORT, 'test installation failure'); END;",
    )
    .unwrap();
    let batch = format!(
        "{}\n{}",
        json!({"name":"Broken","exe":bad}),
        json!({"name":"Good","exe":good})
    );
    let report = cli(dir, &["import", "--json"], &batch, false);
    assert_eq!(report["counts"]["failed"], 1);
    assert_eq!(report["rows"][0]["changes"], json!([]));
    assert_eq!(report["counts"]["added"], 1);
    let games = inventory(dir);
    assert_eq!(games.as_array().unwrap().len(), 1);
    assert_eq!(games[0]["name"], "Good");
    assert_eq!(
        db.query_row("SELECT count(*) FROM entry_revisions", [], |row| row
            .get::<_, i64>(0))
            .unwrap(),
        1
    );
}
use std::{
    fs,
    io::Write,
    path::Path,
    process::{Command, Stdio},
};

fn cli(dir: &Path, args: &[&str], stdin: &str, ok: bool) -> Value {
    let mut child = Command::new(env!("CARGO_BIN_EXE_game-launcher"))
        .env("GAME_LAUNCHER_DATA_DIR", dir)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(stdin.as_bytes())
        .unwrap();
    let output = child.wait_with_output().unwrap();
    assert_eq!(output.status.success(), ok, "{output:?}");
    serde_json::from_slice(&output.stdout).unwrap()
}
fn inventory(dir: &Path) -> Value {
    cli(dir, &["list", "--json"], "", true)
}
fn import(dir: &Path, data: &Value) -> Value {
    cli(
        dir,
        &["import", "--json", "--overwrite"],
        &data.to_string(),
        true,
    )
}

#[test]
fn simulate_and_commit_partial_batch() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let dir = root.join("library");
    let exe = root.join("测试.exe");
    fs::write(&exe, []).unwrap();
    let row = json!({"name":"测试","exe":exe,"cover":"bad.jpg","save_dir":root.join("missing")});
    let batch = format!(
        "\u{feff}{row}\r\nbad\n\n{row}\n{}",
        json!({"name":"Other","exe":root.join("missing.exe")})
    );
    let preview = cli(&dir, &["import", "--dry-run", "--json"], &batch, false);
    assert!(!dir.join("library.sqlite3").exists());
    assert_eq!(preview["counts"]["added"], 1);
    assert_eq!(preview["counts"]["unchanged"], 1);
    assert_eq!(preview["counts"]["failed"], 2);
    assert_eq!(preview["rows"][2]["line"], 4);
    assert_eq!(preview["rows"][0]["warnings"].as_array().unwrap().len(), 2);
    let result = cli(&dir, &["import", "--json"], &batch, false);
    assert_eq!(preview["rows"], result["rows"]);
    assert_eq!(inventory(&dir).as_array().unwrap().len(), 1);
    let rename = json!({"name":"Rename","exe":exe});
    let preview = cli(
        &dir,
        &["import", "--dry-run", "--overwrite", "--json"],
        &rename.to_string(),
        true,
    );
    assert_eq!(preview["counts"]["updated"], 1);
    assert_eq!(inventory(&dir)[0]["name"], "测试");
}

#[test]
fn file_cover_and_non_destructive_merge() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    let exe = dir.join("hello.exe");
    fs::write(&exe, []).unwrap();
    image::RgbImage::new(2, 3)
        .save(dir.join("image.png"))
        .unwrap();
    let file = dir.join("games.jsonl");
    let first = json!({"name":"Original","exe":exe,"cover":"image.png","args":["-a"]});
    fs::write(&file, first.to_string()).unwrap();
    let run = || {
        cli(
            dir,
            &[
                "import",
                "--json",
                "--overwrite",
                "--file",
                file.to_str().unwrap(),
            ],
            "",
            true,
        )
    };
    assert_eq!(run()["counts"]["added"], 1);
    assert_eq!(run()["counts"]["unchanged"], 1);
    let edit = json!({"name":"New","exe":dir.join("HELLO.EXE"),"cwd":dir,"args":["-b"]});
    let keep = cli(dir, &["import", "--json"], &edit.to_string(), true);
    assert_eq!(keep["rows"][0]["changes"], json!(["cwd"]));
    assert_eq!(inventory(dir)[0]["name"], "Original");
    assert_eq!(import(dir, &edit)["counts"]["updated"], 1);
    let empty = json!({"name":"New","exe":exe,"cwd":"","args":[],"cover":null});
    assert_eq!(import(dir, &empty)["counts"]["unchanged"], 1);
    let list = inventory(dir);
    assert_eq!(list[0]["has_cover"], true);
    assert_eq!(list[0]["args"], json!(["-b"]));
    assert_eq!(list[0]["cwd"], json!(dir));
}

#[test]
fn link_synced_entry_and_reject_conflicts() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let a = root.join("A");
    let b = root.join("B");
    let exe = root.join("a.exe");
    let other = root.join("b.exe");
    fs::write(&exe, []).unwrap();
    fs::write(&other, []).unwrap();
    import(&a, &json!({"name":"Example","exe":exe}));
    let sync = ["sync-library", root.to_str().unwrap()];
    cli(&a, &sync, "", true);
    cli(&b, &sync, "", true);
    let id = inventory(&a)[0]["shared_id"].clone();
    let mut data = json!({"name":"Example","exe":other});
    assert_eq!(import(&b, &data)["counts"]["skipped"], 1);
    data["shared_id"] = id.clone();
    assert_eq!(import(&b, &data)["counts"]["linked"], 1);
    assert_eq!(inventory(&b)[0]["shared_id"], id);
    assert_eq!(inventory(&a)[0]["exe"], json!(exe));
    data["exe"] = json!(exe);
    assert_eq!(import(&b, &data)["counts"]["skipped"], 1);
    data["shared_id"] = json!("unknown");
    assert_eq!(
        cli(&b, &["import", "--json"], &data.to_string(), false)["counts"]["failed"],
        1
    );
    let mut library = game_launcher::Library::open(&b).unwrap();
    library
        .set_archived(inventory(&b)[0]["id"].as_i64().unwrap(), true)
        .unwrap();
    assert_eq!(
        import(&b, &json!({"name":"Changed","exe":other}))["counts"]["skipped"],
        1
    );
    assert_eq!(inventory(&b), json!([]));
    assert_eq!(
        cli(&b, &["list", "--archived", "--json"], "", true)[0]["name"],
        "Example"
    );
}
