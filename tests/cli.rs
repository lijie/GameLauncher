#![cfg(windows)]

use serde_json::Value;
use std::path::Path;
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};
use tempfile::TempDir;

const CLI: &str = env!("CARGO_BIN_EXE_game-launcher");

fn command(data: &TempDir, args: &[&str]) -> Command {
    let mut command = Command::new(CLI);
    command
        .env("GAME_LAUNCHER_DATA_DIR", data.path())
        .args(args);
    command
}

fn invoke(data: &TempDir, args: &[&str]) -> Output {
    command(data, args).output().unwrap()
}

fn json(output: Output) -> Value {
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    serde_json::from_slice(&output.stdout).unwrap()
}

fn assert_already_running(output: Output) {
    assert!(!output.status.success());
    let message = String::from_utf8_lossy(&output.stderr);
    assert!(message.contains("游戏正在运行"), "{message}");
}

#[test]
fn paths_of_the_wrong_type_do_not_create_library_entries() {
    let data = TempDir::new().unwrap();
    let folder = data.path().join("folder.exe");
    let file = data.path().join("file.exe");
    std::fs::create_dir(&folder).unwrap();
    std::fs::write(&file, []).unwrap();
    let folder = folder.to_str().unwrap();
    let file = file.to_str().unwrap();

    assert!(
        !invoke(&data, &["add", "Invalid executable", folder])
            .status
            .success()
    );
    assert!(
        !invoke(
            &data,
            &["add", "Invalid working directory", file, "--cwd", file]
        )
        .status
        .success()
    );
    assert!(
        !invoke(
            &data,
            &["add", "Invalid save directory", file, "--save-dir", file]
        )
        .status
        .success()
    );
    assert_eq!(json(invoke(&data, &["list"])), serde_json::json!([]));
}

#[test]
fn a_save_directory_can_be_configured_when_adding_or_editing_a_local_installation() {
    let first_pc = TempDir::new().unwrap();
    let second_pc = TempDir::new().unwrap();
    let executable = first_pc.path().join("game.exe");
    let first_saves = first_pc.path().join("游戏存档");
    let moved_saves = first_pc.path().join("New saves");
    let second_saves = second_pc.path().join("Different saves");

    let first_game = json(invoke(
        &first_pc,
        &[
            "add",
            "Shared game",
            executable.to_str().unwrap(),
            "--save-dir",
            first_saves.to_str().unwrap(),
        ],
    ));
    let second_game = json(invoke(
        &second_pc,
        &["add", "Shared game", executable.to_str().unwrap()],
    ));
    assert_eq!(first_game["id"], second_game["id"]);
    let id = first_game["id"].as_i64().unwrap().to_string();

    let save_directory = |data: &TempDir| {
        json(invoke(data, &["show", &id]))["installation"]["save_directory"].clone()
    };
    assert_eq!(save_directory(&first_pc), first_saves.to_str().unwrap());
    assert_eq!(save_directory(&second_pc), Value::Null);

    for (data, saves) in [(&first_pc, &moved_saves), (&second_pc, &second_saves)] {
        json(invoke(
            data,
            &["edit", &id, "--save-dir", saves.to_str().unwrap()],
        ));
    }
    json(invoke(&first_pc, &["edit", &id, "--title", "Renamed game"]));
    assert_eq!(save_directory(&first_pc), moved_saves.to_str().unwrap());
    assert_eq!(save_directory(&second_pc), second_saves.to_str().unwrap());

    json(invoke(&first_pc, &["edit", &id, "--clear-save-dir"]));
    assert_eq!(save_directory(&first_pc), Value::Null);
    assert_eq!(save_directory(&second_pc), second_saves.to_str().unwrap());
}

#[test]
fn synced_save_versions_can_be_restored_before_launch_and_old_progress_is_recoverable() {
    let a = TempDir::new().unwrap();
    let b = TempDir::new().unwrap();
    let cloud_a = a.path().join("Drive A/GameLauncherSave/GameA");
    let cloud_b = b.path().join("Drive B/GameLauncherSave/GameA");
    let saves_a = a.path().join("存档 A");
    let saves_b = b.path().join("存档 B");
    let play_a = a.path().join("Game A");
    let play_b = b.path().join("Game B");
    let id_a = add_game_with_finish_signal(&a, "GameA", &play_a);
    let id_b = add_game_with_finish_signal(&b, "GameA - B", &play_b);

    for (data, id, save, cloud) in [
        (&a, id_a.as_str(), &saves_a, &cloud_a),
        (&b, id_b.as_str(), &saves_b, &cloud_b),
    ] {
        std::fs::create_dir_all(cloud).unwrap();
        std::fs::create_dir_all(save.join("slots/empty")).unwrap();
        json(invoke(
            data,
            &["edit", id, "--save-dir", save.to_str().unwrap()],
        ));
        assert!(
            !invoke(data, &["saves", "configure", id, save.to_str().unwrap()])
                .status
                .success()
        );
        json(invoke(
            data,
            &["saves", "configure", id, cloud.to_str().unwrap()],
        ));
        let details = json(invoke(data, &["show", id]));
        assert_eq!(
            details["save_sync"]["directory"],
            std::path::absolute(cloud).unwrap().to_str().unwrap()
        );
        assert_eq!(
            details["installation"]["save_directory"],
            save.to_str().unwrap()
        );
    }
    std::fs::write(saves_b.join("old.dat"), b"progress on B").unwrap();

    json(
        command(&a, &["launch", &id_a])
            .env("COMPUTERNAME", "fixture-A")
            .output()
            .unwrap(),
    );
    std::fs::write(saves_a.join("progress.dat"), b"progress on A").unwrap();
    std::fs::write(saves_a.join("slots/第二个存档.dat"), b"second file").unwrap();
    assert_already_running(invoke(&a, &["saves", "snapshot", &id_a]));
    assert_eq!(
        json(invoke(&a, &["saves", "list", &id_a])),
        serde_json::json!([])
    );
    finish_game(&a, &id_a, &play_a);
    let versions_a = wait_for_save_versions(&a, &id_a, 1);
    let version = versions_a[0]["id"].as_str().unwrap();
    assert_eq!(versions_a[0]["device"], "fixture-A");
    assert!(versions_a[0]["created_unix_ms"].is_u64());
    // The copy represents delivery by Drive to the second computer.
    let file_name = format!("{version}.zip");
    std::fs::copy(cloud_a.join(&file_name), cloud_b.join(&file_name)).unwrap();
    assert_eq!(wait_for_save_versions(&b, &id_b, 1), versions_a);

    json(
        command(&b, &["launch", &id_b])
            .env("COMPUTERNAME", "fixture-B")
            .output()
            .unwrap(),
    );
    assert_eq!(
        std::fs::read(saves_b.join("old.dat")).unwrap(),
        b"progress on B"
    );
    assert_already_running(invoke(&b, &["saves", "restore-launch", &id_b, version]));
    finish_game(&b, &id_b, &play_b);
    let versions_b = wait_for_save_versions(&b, &id_b, 2);
    assert!(
        versions_b
            .as_array()
            .unwrap()
            .iter()
            .any(|item| item["device"] == "fixture-B")
    );
    std::fs::remove_file(play_b.join("finish.txt")).unwrap();

    let incomplete = "9999999999000_0123456789abcdef0123456789abcdef_fixture";
    std::fs::write(cloud_b.join(format!("{incomplete}.zip")), b"partial ZIP").unwrap();
    assert!(
        !invoke(&b, &["saves", "restore-launch", &id_b, incomplete])
            .status
            .success()
    );
    assert_eq!(
        std::fs::read(saves_b.join("old.dat")).unwrap(),
        b"progress on B"
    );
    assert_eq!(
        json(invoke(&b, &["saves", "list", &id_b, "--backup"])),
        serde_json::json!([])
    );
    std::fs::remove_file(cloud_b.join(format!("{incomplete}.zip"))).unwrap();

    json(invoke(&b, &["saves", "restore-launch", &id_b, version]));
    assert_eq!(
        std::fs::read(saves_b.join("progress.dat")).unwrap(),
        b"progress on A"
    );
    assert_eq!(
        std::fs::read(saves_b.join("slots/第二个存档.dat")).unwrap(),
        b"second file"
    );
    assert!(saves_b.join("slots/empty").is_dir());
    assert!(!saves_b.join("old.dat").exists());
    let backups = json(invoke(&b, &["saves", "list", &id_b, "--backup"]));
    let backup = backups[0]["id"].as_str().unwrap();
    finish_game(&b, &id_b, &play_b);
    wait_for_save_versions(&b, &id_b, 3);
    std::fs::remove_file(play_b.join("finish.txt")).unwrap();

    json(invoke(
        &b,
        &["saves", "restore-launch", &id_b, backup, "--backup"],
    ));
    assert_eq!(
        std::fs::read(saves_b.join("old.dat")).unwrap(),
        b"progress on B"
    );
    assert!(!saves_b.join("progress.dat").exists());
    finish_game(&b, &id_b, &play_b);
    wait_for_save_versions(&b, &id_b, 4);
}

fn wait_for_save_versions(data: &TempDir, game: &str, count: usize) -> Value {
    let deadline = Instant::now() + Duration::from_secs(15);
    loop {
        let versions = json(invoke(data, &["saves", "list", game]));
        if versions.as_array().unwrap().len() >= count {
            return versions;
        }
        assert!(Instant::now() < deadline, "Save versions never appeared");
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[test]
fn an_unavailable_sync_folder_keeps_the_local_game_and_the_failed_snapshot_can_be_retried() {
    let data = TempDir::new().unwrap();
    let cwd = data.path().join("Play");
    let saves = data.path().join("Local saves");
    let sync = data.path().join("Drive/GameA");
    let id = add_game_with_finish_signal(&data, "GameA", &cwd);
    std::fs::create_dir(&saves).unwrap();
    std::fs::create_dir_all(&sync).unwrap();
    std::fs::write(saves.join("progress.dat"), b"local progress").unwrap();
    json(invoke(
        &data,
        &["edit", &id, "--save-dir", saves.to_str().unwrap()],
    ));
    json(invoke(
        &data,
        &["saves", "configure", &id, sync.to_str().unwrap()],
    ));
    let unavailable = sync.with_file_name("offline");
    std::fs::rename(&sync, &unavailable).unwrap();

    json(invoke(&data, &["launch", &id]));
    finish_game(&data, &id, &cwd);
    let deadline = Instant::now() + Duration::from_secs(15);
    loop {
        let details = json(invoke(&data, &["show", &id]));
        if details["save_sync"]["last_snapshot_error"].is_string() {
            break;
        }
        assert!(Instant::now() < deadline, "Failed snapshot never reported");
        std::thread::sleep(Duration::from_millis(50));
    }
    assert_eq!(
        std::fs::read(saves.join("progress.dat")).unwrap(),
        b"local progress"
    );
    std::fs::rename(&unavailable, &sync).unwrap();
    let retried = json(invoke(&data, &["saves", "snapshot", &id]));
    assert_eq!(
        wait_for_save_versions(&data, &id, 1)[0]["id"],
        retried["id"]
    );
    assert!(json(invoke(&data, &["show", &id]))["save_sync"]["last_snapshot_error"].is_null());
}

#[test]
fn an_unlaunchable_game_creates_no_play_session() {
    let data = TempDir::new().unwrap();
    let exe = data.path().join("missing.exe");
    let added = json(invoke(&data, &["add", "Missing", exe.to_str().unwrap()]));
    let id = added["id"].as_i64().unwrap().to_string();

    assert!(!invoke(&data, &["launch", &id]).status.success());
    assert_eq!(
        json(invoke(&data, &["sessions", &id])),
        serde_json::json!([])
    );
    assert_eq!(
        json(invoke(&data, &["stats", &id])),
        serde_json::json!({
            "first_played_unix_ms": null,
            "last_played_unix_ms": null,
            "total_played_ms": 0
        })
    );
}

#[test]
fn a_game_keeps_its_cover_when_replacement_cannot_be_decoded() {
    let data = TempDir::new().unwrap();
    let game = json(invoke(&data, &["add", "Cover fixture", "fixture.exe"]));
    let id = game["id"].as_i64().unwrap();
    let id_arg = id.to_string();
    let cover = data.path().join("封面 image");
    let cover_arg = cover.to_str().unwrap();
    let png = b"\x89\x50\x4e\x47\x0d\x0a\x1a\x0a\x00\x00\x00\x0d\x49\x48\x44\x52\x00\x00\
        \x00\x12\x00\x00\x00\x1b\x08\x06\x00\x00\x00\x71\xc1\xdf\x9f\x00\x00\x00\
        \x39\x49\x44\x41\x54\x78\x01\xec\xd2\xb1\x0d\x00\x30\x08\x03\x41\x2b\xfb\
        \xef\x9c\x84\x09\xbe\x00\x51\xbd\x04\x9d\xe5\xe2\xe4\x93\xe4\x4e\x7c\x15\
        \xfd\x9e\xfe\x59\xc4\x86\x1a\x69\xc4\x02\x9c\x70\x47\x1a\xb1\x00\x27\xdc\
        \xd1\xa2\xd1\x03\x00\x00\xff\xff\xd4\xf6\x61\x58\x00\x00\x00\x06\x49\x44\
        \x41\x54\x03\x00\x49\x55\x12\x25\x09\xf9\x34\x16\x00\x00\x00\x00\x49\x45\
        \x4e\x44\xae\x42\x60\x82";
    std::fs::write(&cover, png).unwrap();
    let edited = json(invoke(&data, &["edit", &id_arg, "--cover", cover_arg]));
    assert_eq!(edited["has_cover"], true);
    std::fs::remove_file(&cover).unwrap();
    let library = game_launcher::Library::open(data.path()).unwrap();
    assert_eq!(library.cover(id).unwrap().as_deref(), Some(png.as_slice()));

    for invalid_cover in [
        b"not an image".as_slice(),
        &png[..8],
        &[0xff, 0xd8, 0xff, 0xd9],
    ] {
        std::fs::write(&cover, invalid_cover).unwrap();
        assert!(
            !invoke(&data, &["edit", &id_arg, "--cover", cover_arg])
                .status
                .success()
        );
        assert_eq!(library.cover(id).unwrap().as_deref(), Some(png.as_slice()));
    }

    let edited = json(invoke(&data, &["edit", &id_arg, "--clear-cover"]));
    assert_eq!(edited["has_cover"], false);
    assert!(library.cover(id).unwrap().is_none());
}

#[test]
fn listing_can_find_game_titles_in_the_selected_archive_view() {
    let data = TempDir::new().unwrap();
    let active = json(invoke(&data, &["add", "Étoile 100%", "fixture.exe"]));
    let archived = json(invoke(&data, &["add", "ÉTOILE 50%", "fixture.exe"]));
    let archived_id = archived["id"].as_i64().unwrap().to_string();
    json(invoke(&data, &["archive", &archived_id]));
    json(invoke(&data, &["add", "Étoile 1001", "fixture.exe"]));

    assert_eq!(
        json(invoke(&data, &["list", "--search", "  ÉTOILE 100%  "])),
        serde_json::json!([active])
    );
    assert_eq!(
        json(invoke(&data, &["list", "--archived", "--search", "étoile"])),
        serde_json::json!([archived])
    );
}

fn add_game_with_finish_signal(data: &TempDir, title: &str, cwd: &Path) -> String {
    std::fs::create_dir(cwd).unwrap();
    let powershell = std::path::PathBuf::from(std::env::var_os("SystemRoot").unwrap())
        .join("System32/WindowsPowerShell/v1.0/powershell.exe");
    let game = json(invoke(
        data,
        &[
            "add",
            title,
            powershell.to_str().unwrap(),
            "--cwd",
            cwd.to_str().unwrap(),
            "--arg=-NoProfile",
            "--arg=-Command",
            concat!(
                "--arg=Set-Content -LiteralPath 'launch result.txt' -Value 'configured argument'; ",
                "for ($i = 0; $i -lt 800; $i++) { ",
                "if (Test-Path -LiteralPath 'finish.txt') { exit 0 }; ",
                "Start-Sleep -Milliseconds 50 }; exit 1"
            ),
        ],
    ));
    game["id"].as_i64().unwrap().to_string()
}

fn finish_game(data: &TempDir, id: &str, cwd: &Path) -> Value {
    std::fs::write(cwd.join("finish.txt"), []).unwrap();
    let deadline = Instant::now() + Duration::from_secs(15);
    loop {
        let sessions = json(invoke(data, &["sessions", id]));
        if sessions[0]["ended_unix_ms"].is_u64() {
            return sessions;
        }
        assert!(Instant::now() < deadline, "Play session did not finish");
        std::thread::sleep(Duration::from_millis(100));
    }
}

#[test]
fn recent_games_reorder_when_a_play_session_finishes() {
    let data = TempDir::new().unwrap();
    let first_cwd = data.path().join("First game");
    let second_cwd = data.path().join("Second game");
    let first = add_game_with_finish_signal(&data, "Zulu Galaxy", &first_cwd);
    let second = add_game_with_finish_signal(&data, "Beta Galaxy", &second_cwd);
    json(invoke(&data, &["add", "Alpha Galaxy", "fixture.exe"]));
    json(invoke(&data, &["add", "Another game", "fixture.exe"]));

    let recent_titles = || {
        let games = json(invoke(&data, &["list", "--search", "galaxy", "--recent"]));
        games
            .as_array()
            .unwrap()
            .iter()
            .map(|game| game["title"].as_str().unwrap().to_owned())
            .collect::<Vec<_>>()
    };
    assert_eq!(
        recent_titles(),
        ["Alpha Galaxy", "Beta Galaxy", "Zulu Galaxy"]
    );

    json(invoke(&data, &["launch", &first]));
    assert_eq!(
        recent_titles(),
        ["Alpha Galaxy", "Beta Galaxy", "Zulu Galaxy"]
    );
    finish_game(&data, &first, &first_cwd);
    assert_eq!(
        recent_titles(),
        ["Zulu Galaxy", "Alpha Galaxy", "Beta Galaxy"]
    );

    json(invoke(&data, &["launch", &second]));
    finish_game(&data, &second, &second_cwd);
    assert_eq!(
        recent_titles(),
        ["Beta Galaxy", "Zulu Galaxy", "Alpha Galaxy"]
    );
}

#[test]
fn launch_returns_while_the_game_is_running_and_saves_its_session_after_exit() {
    let data = TempDir::new().unwrap();
    let cwd = data.path().join("Game working directory");
    let launch_result = cwd.join("launch result.txt");
    let id = add_game_with_finish_signal(&data, "Process fixture", &cwd);
    let mut first_played = Value::Null;
    let mut total_played_ms = 0;
    let mut previous_stats = json(invoke(&data, &["stats", &id]));

    for play in 1..=2 {
        let receipt = json(invoke(&data, &["launch", &id]));
        let active = json(invoke(&data, &["sessions", &id]));
        assert_eq!(active[0]["id"], receipt["session_id"]);
        assert_eq!(active[0]["game_pid"], receipt["game_pid"]);
        assert_eq!(active[0]["worker_pid"], receipt["worker_pid"]);
        assert_eq!(active[0]["status"], "active");
        assert!(active[0]["ended_unix_ms"].is_null());
        assert_already_running(invoke(&data, &["launch", &id]));
        assert_eq!(json(invoke(&data, &["stats", &id])), previous_stats);

        let idle_time = Duration::from_millis(250);
        std::thread::sleep(idle_time);
        let sessions = finish_game(&data, &id, &cwd);
        let completed = &sessions[0];
        let duration = completed["duration_ms"].as_u64().unwrap();
        assert_eq!(completed["id"], receipt["session_id"]);
        assert_eq!(completed["status"], "completed");
        assert_eq!(completed["exit_code"], 0);
        assert!(u128::from(duration) >= idle_time.as_millis());
        assert_eq!(sessions.as_array().unwrap().len(), play);
        assert_eq!(
            std::fs::read_to_string(&launch_result).unwrap().trim(),
            "configured argument"
        );
        std::fs::remove_file(&launch_result).unwrap();
        std::fs::remove_file(cwd.join("finish.txt")).unwrap();

        let last_played = &completed["started_unix_ms"];
        if play == 1 {
            first_played = last_played.clone();
        }
        total_played_ms += duration;
        previous_stats = json(invoke(&data, &["stats", &id]));
        assert_eq!(
            previous_stats,
            serde_json::json!({
                "first_played_unix_ms": first_played,
                "last_played_unix_ms": last_played,
                "total_played_ms": total_played_ms
            })
        );
    }
}

#[test]
fn editing_a_reinstalled_game_keeps_its_play_history() {
    let data = TempDir::new().unwrap();
    let old_cwd = data.path().join("Old working directory");
    let id = add_game_with_finish_signal(&data, "Before reinstall", &old_cwd);
    json(invoke(&data, &["launch", &id]));
    let old_sessions = finish_game(&data, &id, &old_cwd);
    let old_stats = json(invoke(&data, &["stats", &id]));

    let new_cwd = data.path().join("New working directory");
    std::fs::create_dir(&new_cwd).unwrap();
    let new_exe = data.path().join("Reinstalled.exe");
    let cmd =
        std::path::PathBuf::from(std::env::var_os("SystemRoot").unwrap()).join("System32/cmd.exe");
    std::fs::copy(cmd, &new_exe).unwrap();

    let edited = json(invoke(
        &data,
        &[
            "edit",
            &id,
            "--title",
            "After reinstall",
            "--exe",
            new_exe.to_str().unwrap(),
            "--cwd",
            new_cwd.to_str().unwrap(),
            "--arg=/d",
            "--arg=/c",
            "--arg=echo new configuration>reinstalled.txt",
        ],
    ));
    assert_eq!(edited["id"].as_i64().unwrap().to_string(), id);
    assert_eq!(edited["title"], "After reinstall");
    assert_eq!(json(invoke(&data, &["sessions", &id])), old_sessions);
    assert_eq!(json(invoke(&data, &["stats", &id])), old_stats);

    json(invoke(&data, &["launch", &id]));
    let sessions = finish_game(&data, &id, &new_cwd);
    assert_eq!(sessions.as_array().unwrap().len(), 2);
    assert_eq!(sessions[1], old_sessions[0]);
    assert_eq!(sessions[0]["exit_code"], 0);
    assert_eq!(
        std::fs::read_to_string(new_cwd.join("reinstalled.txt"))
            .unwrap()
            .trim(),
        "new configuration"
    );
}

#[test]
fn restoring_an_archived_game_brings_back_its_installation_and_history() {
    let data = TempDir::new().unwrap();
    let cwd = data.path().join("Archived game working directory");
    let id = add_game_with_finish_signal(&data, "Archived game", &cwd);
    let original = json(invoke(&data, &["list"]));
    json(invoke(&data, &["launch", &id]));

    json(invoke(&data, &["archive", &id]));
    assert_eq!(json(invoke(&data, &["list"])), serde_json::json!([]));
    assert_eq!(json(invoke(&data, &["list", "--archived"])), original);
    let old_sessions = finish_game(&data, &id, &cwd);
    let old_stats = json(invoke(&data, &["stats", &id]));
    assert_eq!(old_sessions[0]["status"], "completed");

    json(invoke(&data, &["restore", &id]));
    assert_eq!(json(invoke(&data, &["list"])), original);
    assert_eq!(
        json(invoke(&data, &["list", "--archived"])),
        serde_json::json!([])
    );
    assert_eq!(json(invoke(&data, &["stats", &id])), old_stats);
    let launch_result = cwd.join("launch result.txt");
    std::fs::remove_file(&launch_result).unwrap();
    std::fs::remove_file(cwd.join("finish.txt")).unwrap();

    json(invoke(&data, &["launch", &id]));
    let sessions = finish_game(&data, &id, &cwd);
    assert_eq!(sessions.as_array().unwrap().len(), 2);
    assert_eq!(sessions[1], old_sessions[0]);
    assert_eq!(sessions[0]["exit_code"], 0);
    assert_eq!(
        std::fs::read_to_string(launch_result).unwrap().trim(),
        "configured argument"
    );
}

#[test]
fn concurrent_launches_share_one_session_per_game_and_keep_each_games_play_time() {
    let data = TempDir::new().unwrap();
    let first_cwd = data.path().join("First working directory");
    let second_cwd = data.path().join("Second working directory");
    let first_id = add_game_with_finish_signal(&data, "First fixture", &first_cwd);
    let second_id = add_game_with_finish_signal(&data, "Second fixture", &second_cwd);

    let requests = [&first_id, &first_id, &second_id].map(|id| {
        command(&data, &["launch", id])
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap()
    });
    let [first, duplicate, second] = requests.map(|request| request.wait_with_output().unwrap());
    let (first, duplicate) = if first.status.success() {
        (first, duplicate)
    } else {
        (duplicate, first)
    };
    let first = json(first);
    assert_already_running(duplicate);
    let second = json(second);
    assert_ne!(first["game_pid"], second["game_pid"]);

    for (id, receipt, cwd) in [
        (&first_id, first, &first_cwd),
        (&second_id, second, &second_cwd),
    ] {
        let active = json(invoke(&data, &["sessions", id]));
        assert_eq!(active.as_array().unwrap().len(), 1);
        assert_eq!(active[0]["id"], receipt["session_id"]);
        assert_eq!(active[0]["game_pid"], receipt["game_pid"]);
        assert!(active[0]["ended_unix_ms"].is_null());
        assert_eq!(json(invoke(&data, &["stats", id]))["total_played_ms"], 0);

        let sessions = finish_game(&data, id, cwd);
        let completed = &sessions[0];
        assert_eq!(sessions.as_array().unwrap().len(), 1);
        assert_eq!(completed["id"], receipt["session_id"]);
        assert_eq!(completed["exit_code"], 0);
        assert!(completed["duration_ms"].as_u64().unwrap() > 0);
        assert_eq!(
            json(invoke(&data, &["stats", id])),
            serde_json::json!({
                "first_played_unix_ms": completed["started_unix_ms"],
                "last_played_unix_ms": completed["started_unix_ms"],
                "total_played_ms": completed["duration_ms"]
            })
        );
    }
}

#[test]
fn clock_adjustments_do_not_reorder_completed_play_sessions() {
    let data = TempDir::new().unwrap();
    let executable = data.path().join("game.exe");
    let game = json(invoke(
        &data,
        &[
            "add",
            "Clock adjustment fixture",
            executable.to_str().unwrap(),
        ],
    ));
    let id = game["id"].as_i64().unwrap();
    let database = rusqlite::Connection::open(data.path().join("library.sqlite3")).unwrap();
    // Seed completed sessions recorded on either side of a system clock adjustment.
    database
        .execute(
            "INSERT INTO play_sessions
                (game_id, game_pid, worker_pid, started_unix_ms, ended_unix_ms, duration_ms, exit_code)
             VALUES (?1, 1, 2, 2000, 2400, 400, 0),
                    (?1, 3, 4, 1000, 1600, 600, 0)",
            [id],
        )
        .unwrap();
    drop(database);

    assert_eq!(
        json(invoke(&data, &["stats", &id.to_string()])),
        serde_json::json!({
            "first_played_unix_ms": 2000,
            "last_played_unix_ms": 1000,
            "total_played_ms": 1000
        })
    );
}

#[test]
fn a_lost_worker_is_recovered_once_at_its_last_saved_duration() {
    use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
    use windows_sys::Win32::Foundation::WAIT_OBJECT_0;
    use windows_sys::Win32::System::Threading::{
        OpenProcess, PROCESS_SYNCHRONIZE, PROCESS_TERMINATE, TerminateProcess, WaitForSingleObject,
    };

    let data = TempDir::new().unwrap();
    let cwd = data.path().join("Interrupted game");
    let id = add_game_with_finish_signal(&data, "Interrupted game", &cwd);
    let receipt = json(invoke(&data, &["launch", &id]));
    let worker_pid = receipt["worker_pid"].as_u64().unwrap() as u32;
    let worker = unsafe { OpenProcess(PROCESS_SYNCHRONIZE | PROCESS_TERMINATE, 0, worker_pid) };
    assert!(!worker.is_null());
    let worker = unsafe { OwnedHandle::from_raw_handle(worker) };
    let game_pid = receipt["game_pid"].as_u64().unwrap() as u32;
    let game = unsafe { OpenProcess(PROCESS_SYNCHRONIZE, 0, game_pid) };
    assert!(!game.is_null());
    let game = unsafe { OwnedHandle::from_raw_handle(game) };

    let deadline = Instant::now() + Duration::from_secs(15);
    loop {
        let sessions = json(invoke(&data, &["sessions", &id]));
        let session = &sessions[0];
        assert!(session["ended_unix_ms"].is_null());
        if session["duration_ms"]
            .as_u64()
            .is_some_and(|duration| duration > 0)
        {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "Play session did not save progress"
        );
        std::thread::sleep(Duration::from_millis(100));
    }
    assert_eq!(json(invoke(&data, &["stats", &id]))["total_played_ms"], 0);

    assert_ne!(unsafe { TerminateProcess(worker.as_raw_handle(), 1) }, 0);
    assert_eq!(
        unsafe { WaitForSingleObject(worker.as_raw_handle(), 5000) },
        WAIT_OBJECT_0
    );
    assert_already_running(invoke(&data, &["launch", &id]));
    let stopped = json(invoke(&data, &["sessions", &id]));
    assert_eq!(stopped[0]["status"], "active");
    let checkpoint = stopped[0]["duration_ms"].as_u64().unwrap();
    std::fs::write(cwd.join("finish.txt"), []).unwrap();
    assert_eq!(
        unsafe { WaitForSingleObject(game.as_raw_handle(), 5000) },
        WAIT_OBJECT_0
    );
    std::thread::sleep(Duration::from_millis(250));

    let stats = json(invoke(&data, &["stats", &id]));
    let sessions = json(invoke(&data, &["sessions", &id]));
    let recovered = &sessions[0];
    assert_eq!(sessions.as_array().unwrap().len(), 1);
    assert_eq!(recovered["id"], receipt["session_id"]);
    assert_eq!(recovered["status"], "interrupted");
    assert!(recovered["ended_unix_ms"].is_u64());
    assert!(recovered["exit_code"].is_null());
    assert_eq!(recovered["duration_ms"], checkpoint);
    assert_eq!(
        stats,
        serde_json::json!({
            "first_played_unix_ms": recovered["started_unix_ms"],
            "last_played_unix_ms": recovered["started_unix_ms"],
            "total_played_ms": checkpoint
        })
    );
    assert_eq!(json(invoke(&data, &["stats", &id])), stats);
    assert_eq!(json(invoke(&data, &["sessions", &id])), sessions);
}

#[test]
fn a_legacy_library_keeps_its_installation_and_recovers_an_interruption() {
    let data = TempDir::new().unwrap();
    let database = rusqlite::Connection::open(data.path().join("library.sqlite3")).unwrap();
    database
        .execute_batch(
            "CREATE TABLE games (id INTEGER PRIMARY KEY, title TEXT NOT NULL, cover BLOB);
         CREATE TABLE installations (
             game_id INTEGER PRIMARY KEY REFERENCES games(id),
             executable TEXT NOT NULL,
             args TEXT NOT NULL,
             working_directory TEXT
         );
         CREATE TABLE play_sessions (
             id INTEGER PRIMARY KEY,
             game_id INTEGER NOT NULL REFERENCES games(id),
             game_pid INTEGER NOT NULL,
             worker_pid INTEGER NOT NULL,
             started_unix_ms INTEGER NOT NULL,
             ended_unix_ms INTEGER,
             duration_ms INTEGER,
             exit_code INTEGER
         );
         INSERT INTO games (id, title) VALUES (1, 'Legacy fixture');
         INSERT INTO installations VALUES (1, 'game.exe', '[\"-windowed\"]', NULL);
         INSERT INTO play_sessions VALUES (1, 1, 1, 2, 1000, 1400, 400, 0),
                                          (2, 1, 3, 0, 2000, NULL, NULL, NULL);",
        )
        .unwrap();
    drop(database);

    let games = json(invoke(&data, &["list"]));
    assert_eq!(games[0]["title"], "Legacy fixture");
    let details = json(invoke(&data, &["show", "1"]));
    assert_eq!(
        details["installation"],
        serde_json::json!({
            "executable": "game.exe",
            "args": ["-windowed"],
            "working_directory": null,
            "save_directory": null
        })
    );
    assert_eq!(
        json(invoke(&data, &["list", "--archived"])),
        serde_json::json!([])
    );
    let sessions = json(invoke(&data, &["sessions", "1"]));
    assert_eq!(sessions[0]["status"], "interrupted");
    assert_eq!(sessions[0]["ended_unix_ms"], 2000);
    assert_eq!(sessions[0]["duration_ms"], 0);
    assert_eq!(sessions[1]["status"], "completed");
    assert_eq!(
        json(invoke(&data, &["stats", "1"])),
        serde_json::json!({
            "first_played_unix_ms": 1000,
            "last_played_unix_ms": 2000,
            "total_played_ms": 400
        })
    );
}

#[test]
fn reused_process_ids_do_not_keep_an_interrupted_session_active() {
    let data = TempDir::new().unwrap();
    let executable = data.path().join("game.exe");
    let game = json(invoke(
        &data,
        &[
            "add",
            "Reused process fixture",
            executable.to_str().unwrap(),
        ],
    ));
    let id = game["id"].as_i64().unwrap();
    let database = rusqlite::Connection::open(data.path().join("library.sqlite3")).unwrap();
    // Both PIDs exist but belong to this test process, never to this session.
    database
        .execute(
            "INSERT INTO play_sessions
                 (game_id, game_pid, worker_pid, started_unix_ms, worker_token, game_created_at,
                  checkpoint_unix_ms, duration_ms)
             VALUES (?1, ?2, ?2, 2000, lower(hex(randomblob(16))), 1, 2750, 750)",
            rusqlite::params![id, std::process::id()],
        )
        .unwrap();
    drop(database);

    let sessions = json(invoke(&data, &["sessions", &id.to_string()]));
    assert_eq!(sessions[0]["status"], "interrupted");
    assert_eq!(sessions[0]["ended_unix_ms"], 2750);
    assert_eq!(sessions[0]["duration_ms"], 750);
}
