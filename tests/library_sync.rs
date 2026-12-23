#![cfg(windows)]

use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};
use tempfile::TempDir;

fn cli(data: &TempDir, args: &[&str]) -> Value {
    let output = command(data, args).output().unwrap();
    assert!(
        output.status.success(),
        "{args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    serde_json::from_slice(&output.stdout).unwrap()
}

fn command(data: &TempDir, args: &[&str]) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_game-launcher"));
    command
        .env("GAME_LAUNCHER_DATA_DIR", data.path())
        .args(args);
    command
}

fn game_id(game: &Value) -> String {
    game["id"].as_i64().unwrap().to_string()
}

fn cmd_exe() -> PathBuf {
    PathBuf::from(std::env::var_os("SystemRoot").unwrap()).join("System32/cmd.exe")
}

fn drive(data: &TempDir, root: &Path) {
    cli(data, &["drive", "configure", root.to_str().unwrap()]);
}

fn new_installation(data: &TempDir, title: &str, game_command: &str) -> String {
    game_id(&cli(
        data,
        &[
            "add",
            title,
            cmd_exe().to_str().unwrap(),
            "--cwd",
            data.path().to_str().unwrap(),
            "--save-dir",
            data.path().join("saves").to_str().unwrap(),
            "--arg=/d",
            "--arg=/c",
            game_command,
        ],
    ))
}

fn setup_installation(data: &TempDir, id: &str, game_command: &str) {
    cli(
        data,
        &[
            "edit",
            id,
            "--exe",
            cmd_exe().to_str().unwrap(),
            "--cwd",
            data.path().to_str().unwrap(),
            "--save-dir",
            data.path().join("saves").to_str().unwrap(),
            "--arg=/d",
            "--arg=/c",
            game_command,
        ],
    );
}

fn transfer_files(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            transfer_files(&entry.path(), &target);
        } else if !target.exists() {
            fs::copy(entry.path(), target).unwrap();
        }
    }
}

fn wait_for_local_save(data: &TempDir, id: &str, count: usize) {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        if cli(data, &["saves", "list", id, "--local"])
            .as_array()
            .unwrap()
            .len()
            >= count
        {
            // Sync uses the same game lock. A completed ZIP can appear before its Drive write.
            let snapshot = cli(data, &["saves", "status", id]);
            if snapshot["pending"] == 0 || snapshot["drive_error"].is_string() {
                break;
            }
        }
        assert!(Instant::now() < deadline, "Save version did not finish");
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[test]
fn a_reused_entry_restores_the_shared_save_after_a_rename() {
    let a = TempDir::new().unwrap();
    let b = TempDir::new().unwrap();
    let drive = TempDir::new().unwrap();
    for data in [&a, &b] {
        cli(
            data,
            &["drive", "configure", drive.path().to_str().unwrap()],
        );
    }
    let exe =
        std::path::PathBuf::from(std::env::var_os("SystemRoot").unwrap()).join("System32/cmd.exe");
    let saves_a = a.path().join("saves");
    let saves_b = b.path().join("saves");
    std::fs::create_dir(&saves_a).unwrap();
    std::fs::write(saves_a.join("progress.txt"), "from A").unwrap();
    let id_a = game_id(&cli(
        &a,
        &[
            "add",
            "First title",
            exe.to_str().unwrap(),
            "--save-dir",
            saves_a.to_str().unwrap(),
        ],
    ));
    cli(&a, &["saves", "snapshot", &id_a]);
    let original = cli(&b, &["list", "--search", "First title"]);
    let id_b = game_id(&original[0]);
    cli(&a, &["edit", &id_a, "--title", "Updated title"]);
    assert_eq!(
        game_id(&cli(&b, &["list", "--search", "Updated title"])[0]),
        id_b
    );
    cli(
        &b,
        &[
            "edit",
            &id_b,
            "--exe",
            exe.to_str().unwrap(),
            "--save-dir",
            saves_b.to_str().unwrap(),
            "--arg=/d",
            "--arg=/c",
            "--arg=exit 0",
        ],
    );
    cli(&b, &["launch", &id_b]);
    assert_eq!(
        std::fs::read_to_string(saves_b.join("progress.txt")).unwrap(),
        "from A"
    );
}

#[test]
fn offline_save_branches_preserve_progress_until_a_shared_choice_is_published() {
    let a = TempDir::new().unwrap();
    let b = TempDir::new().unwrap();
    let drive_a = TempDir::new().unwrap();
    let drive_b = TempDir::new().unwrap();
    drive(&a, drive_a.path());
    drive(&b, drive_b.path());
    let id_a = new_installation(&a, "Branching game", r"--arg=echo A>saves\progress.txt");
    let progress_a = a.path().join("saves/progress.txt");
    let progress_b = b.path().join("saves/progress.txt");
    fs::create_dir(progress_a.parent().unwrap()).unwrap();
    fs::write(&progress_a, "initial").unwrap();
    let initial = cli(&a, &["saves", "snapshot", &id_a]);
    transfer_files(drive_a.path(), drive_b.path());

    let id_b = game_id(&cli(&b, &["list"])[0]);
    setup_installation(&b, &id_b, r"--arg=echo B>saves\progress.txt");
    cli(&a, &["launch", &id_a]);
    cli(&b, &["launch", &id_b]);
    wait_for_local_save(&a, &id_a, 2);
    wait_for_local_save(&b, &id_b, 1);
    transfer_files(drive_a.path(), drive_b.path());
    transfer_files(drive_b.path(), drive_a.path());
    let b_branch = fs::read(&progress_b).unwrap();
    assert!(b_branch.starts_with(b"B"));
    let conflict = command(&b, &["launch", &id_b]).output().unwrap();
    assert!(!conflict.status.success());
    assert!(String::from_utf8_lossy(&conflict.stderr).contains("--share-local"));
    assert_eq!(fs::read(&progress_b).unwrap(), b_branch);

    cli(&a, &["edit", &id_a, "--arg=/d", "--arg=/c", "--arg=exit 0"]);
    let stale = command(
        &a,
        &[
            "launch",
            &id_a,
            "--share-local",
            "--expect-head",
            initial["id"].as_str().unwrap(),
        ],
    )
    .output()
    .unwrap();
    assert!(!stale.status.success());
    assert!(String::from_utf8_lossy(&stale.stderr).contains("进度已变化"));
    let a_head = cli(&a, &["saves", "status", &id_a]);
    let b_head = cli(&b, &["saves", "status", &id_b]);
    cli(
        &a,
        &[
            "launch",
            &id_a,
            "--share-local",
            "--expect-head",
            a_head["latest_local"]["id"].as_str().unwrap(),
            "--expect-head",
            b_head["latest_local"]["id"].as_str().unwrap(),
        ],
    );
    wait_for_local_save(&a, &id_a, 4);
    transfer_files(drive_a.path(), drive_b.path());

    // The resolution is visible, but B has also played outside the launcher.
    fs::write(&progress_b, "new independent progress").unwrap();
    let conflict = command(&b, &["launch", &id_b]).output().unwrap();
    assert!(!conflict.status.success());
    assert_eq!(
        fs::read_to_string(&progress_b).unwrap(),
        "new independent progress"
    );

    fs::write(&progress_b, b_branch).unwrap();
    cli(&b, &["edit", &id_b, "--arg=/d", "--arg=/c", "--arg=exit 0"]);
    cli(&b, &["launch", &id_b]);
    assert_eq!(
        fs::read(&progress_b).unwrap(),
        fs::read(&progress_a).unwrap()
    );
    wait_for_local_save(&b, &id_b, 2);
    let versions = cli(&b, &["saves", "list", &id_b]);
    assert_eq!(versions.as_array().unwrap().len(), 6);
}

#[test]
fn retry_publishes_the_exit_zip_once_and_first_launch_can_wait_for_drive() {
    let a = TempDir::new().unwrap();
    let b = TempDir::new().unwrap();
    let mount = TempDir::new().unwrap();
    let root = mount.path().join("My Drive");
    let offline = mount.path().join("offline");
    let mirror = TempDir::new().unwrap();
    fs::create_dir(&root).unwrap();
    drive(&a, &root);
    drive(&b, mirror.path());
    let id_a = new_installation(
        &a,
        "Pending game",
        r"--arg=echo from exit>saves\progress.txt",
    );
    fs::create_dir(a.path().join("saves")).unwrap();
    let progress = a.path().join("saves/progress.txt");
    fs::write(&progress, "before launch").unwrap();
    transfer_files(&root, mirror.path());
    let id_b = game_id(&cli(&b, &["list"])[0]);
    setup_installation(&b, &id_b, "--arg=exit 0");
    let first = command(&b, &["launch", &id_b]).output().unwrap();
    assert!(!first.status.success());
    assert!(String::from_utf8_lossy(&first.stderr).contains("--start-new"));
    assert_eq!(cli(&b, &["sessions", &id_b]), serde_json::json!([]));

    fs::rename(&root, &offline).unwrap();
    cli(&a, &["launch", &id_a]);
    wait_for_local_save(&a, &id_a, 1);
    let pending = cli(&a, &["saves", "status", &id_a]);
    assert_eq!(pending["pending"], 1);
    assert!(pending["drive_error"].is_string());
    let version = pending["latest_local"]["id"].as_str().unwrap();
    fs::write(&progress, "changed after exit").unwrap();
    fs::rename(&offline, &root).unwrap();
    cli(&a, &["drive", "sync"]);
    cli(&a, &["drive", "sync"]);
    let shared = cli(&a, &["saves", "list", &id_a]);
    assert_eq!(shared.as_array().unwrap().len(), 1);
    assert_eq!(shared[0]["id"], version);
    assert_eq!(cli(&a, &["saves", "status", &id_a])["pending"], 0);
    transfer_files(&root, mirror.path());
    cli(&b, &["launch", &id_b]);
    assert!(
        fs::read_to_string(b.path().join("saves/progress.txt"))
            .unwrap()
            .starts_with("from exit")
    );
    wait_for_local_save(&b, &id_b, 1);
}

#[test]
fn associating_legacy_entries_keeps_the_chosen_installation_history_and_both_archives() {
    let data = TempDir::new().unwrap();
    let legacy_a = TempDir::new().unwrap();
    let legacy_b = TempDir::new().unwrap();
    let shared = TempDir::new().unwrap();
    let source = new_installation(&data, "Old entry", "--arg=exit 0");
    let target = new_installation(&data, "Shared entry", "--arg=exit 0");
    let other_saves = data.path().join("other-saves");
    let saves = data.path().join("saves");
    fs::create_dir(&saves).unwrap();
    fs::create_dir(&other_saves).unwrap();
    fs::write(saves.join("progress.txt"), "source").unwrap();
    fs::write(other_saves.join("progress.txt"), "target").unwrap();
    cli(
        &data,
        &["edit", &target, "--save-dir", other_saves.to_str().unwrap()],
    );
    for (id, legacy) in [(&source, &legacy_a), (&target, &legacy_b)] {
        cli(
            &data,
            &["saves", "configure", id, legacy.path().to_str().unwrap()],
        );
    }
    cli(&data, &["launch", &source]);
    let deadline = Instant::now() + Duration::from_secs(10);
    let source_versions = loop {
        let versions = cli(&data, &["saves", "list", &source]);
        if !versions.as_array().unwrap().is_empty() {
            break versions;
        }
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(50));
    };
    let target_version = cli(&data, &["saves", "snapshot", &target]);
    drive(&data, shared.path());
    assert!(
        !command(&data, &["drive", "associate", &source, &target])
            .output()
            .unwrap()
            .status
            .success()
    );
    cli(
        &data,
        &[
            "drive",
            "associate",
            &source,
            &target,
            "--installation",
            "source",
        ],
    );
    assert_eq!(cli(&data, &["list"]).as_array().unwrap().len(), 1);
    assert_eq!(
        cli(&data, &["sessions", &target]).as_array().unwrap().len(),
        1
    );
    assert_eq!(
        cli(&data, &["show", &target])["installation"]["save_directory"],
        saves.to_str().unwrap()
    );
    let old = cli(&data, &["saves", "list", &target]);
    assert_eq!(old.as_array().unwrap().len(), 2);
    assert!(
        old.as_array()
            .unwrap()
            .iter()
            .any(|version| version["id"] == source_versions[0]["id"])
    );
    assert!(fs::read_dir(legacy_a.path()).unwrap().next().is_some());
    assert!(fs::read_dir(legacy_b.path()).unwrap().next().is_some());
    cli(
        &data,
        &[
            "saves",
            "restore-launch",
            &target,
            target_version["id"].as_str().unwrap(),
        ],
    );
    assert_eq!(
        fs::read_to_string(saves.join("progress.txt")).unwrap(),
        "target"
    );
    wait_for_local_save(&data, &target, 1);
    cli(&data, &["drive", "sync"]);
    assert_eq!(
        cli(&data, &["saves", "list", &target])
            .as_array()
            .unwrap()
            .len(),
        3
    );
}

#[test]
fn one_entry_syncs_between_different_local_libraries() {
    let a = TempDir::new().unwrap();
    let b = TempDir::new().unwrap();
    let shared = TempDir::new().unwrap();
    let folder = shared.path().to_str().unwrap();
    let cover = a.path().join("cover.png");
    image::RgbImage::from_pixel(2, 2, image::Rgb([64, 128, 255]))
        .save(&cover)
        .unwrap();
    let original = cli(
        &a,
        &[
            "add",
            "Shared game",
            "game-a.exe",
            "--cover",
            cover.to_str().unwrap(),
        ],
    );
    let id_a = game_id(&original);
    let shared_added_time = |data: &TempDir, title: &str| {
        game_launcher::Library::open(data.path())
            .unwrap()
            .browse_overview(false)
            .unwrap()
            .into_iter()
            .find(|entry| entry.game.title == title)
            .unwrap()
            .added_unix_ms
    };
    let added = shared_added_time(&a, "Shared game").unwrap();
    cli(&b, &["add", "Other game", "other.exe"]);

    cli(&a, &["sync-library", folder]);
    cli(&b, &["sync-library", folder]);
    let imported = cli(&b, &["list", "--search", "Shared game"]);
    let id_b = game_id(&imported[0]);
    assert_eq!(imported[0]["has_cover"], true);
    assert_ne!(id_a, id_b);
    assert_eq!(cli(&b, &["show", &id_b])["installation"], Value::Null);
    assert_eq!(shared_added_time(&b, "Shared game"), Some(added));

    cli(
        &a,
        &[
            "edit",
            &id_a,
            "--title",
            "New shared title",
            "--clear-cover",
        ],
    );
    cli(&a, &["sync-library", folder]);
    cli(&b, &["sync-library", folder]);
    cli(&b, &["sync-library", folder]);
    let entries = cli(&b, &["list", "--search", "New shared title"]);
    assert_eq!(entries.as_array().unwrap().len(), 1);
    assert_eq!(game_id(&entries[0]), id_b);
    assert_eq!(entries[0]["has_cover"], false);
    assert_eq!(shared_added_time(&b, "New shared title"), Some(added));
}

#[test]
fn independently_edited_entries_converge_including_archive_status() {
    let a = TempDir::new().unwrap();
    let b = TempDir::new().unwrap();
    let drive_a = TempDir::new().unwrap();
    let drive_b = TempDir::new().unwrap();
    let folder_a = drive_a.path().to_str().unwrap();
    let folder_b = drive_b.path().to_str().unwrap();
    let transfer = |from: &TempDir, to: &TempDir| {
        let source = from.path().join("game-launcher-library-v1");
        let destination = to.path().join("game-launcher-library-v1");
        std::fs::create_dir_all(&destination).unwrap();
        for file in std::fs::read_dir(source).unwrap() {
            let file = file.unwrap();
            std::fs::copy(file.path(), destination.join(file.file_name())).unwrap();
        }
    };

    let original = cli(&a, &["add", "Original title", "game.exe"]);
    let id_a = game_id(&original);
    cli(&a, &["sync-library", folder_a]);
    transfer(&drive_a, &drive_b);
    cli(&b, &["sync-library", folder_b]);
    let id_b = game_id(&cli(&b, &["list"])[0]);

    cli(&a, &["edit", &id_a, "--title", "Title from A"]);
    cli(&b, &["edit", &id_b, "--title", "Title from B"]);
    cli(&b, &["archive", &id_b]);
    cli(&a, &["sync-library", folder_a]);
    cli(&b, &["sync-library", folder_b]);
    transfer(&drive_a, &drive_b);
    transfer(&drive_b, &drive_a);
    for (data, folder) in [(&a, folder_a), (&b, folder_b)] {
        cli(data, &["sync-library", folder]);
        assert_eq!(cli(data, &["list"]), serde_json::json!([]));
        assert_eq!(
            cli(data, &["list", "--archived"])[0]["title"],
            "Title from B"
        );
    }

    // Both devices now edit the same revision offline. Each sees its own edit first.
    cli(&a, &["edit", &id_a, "--title", "Concurrent A"]);
    cli(&b, &["edit", &id_b, "--title", "Concurrent B"]);
    cli(&a, &["sync-library", folder_a]);
    cli(&b, &["sync-library", folder_b]);
    transfer(&drive_a, &drive_b);
    transfer(&drive_b, &drive_a);
    cli(&a, &["sync-library", folder_a]);
    cli(&b, &["sync-library", folder_b]);
    let exchange = drive_a.path().join("game-launcher-library-v1");
    let expected_file = std::fs::read_dir(&exchange)
        .unwrap()
        .map(|file| file.unwrap().file_name())
        .filter(|name| name.to_str().unwrap().contains(".4."))
        .max()
        .unwrap();
    let expected: Value =
        serde_json::from_slice(&std::fs::read(exchange.join(expected_file)).unwrap()).unwrap();
    let winner = cli(&a, &["list", "--archived"])[0]["title"].clone();
    assert_eq!(winner, expected["title"]);
    assert_eq!(cli(&b, &["list", "--archived"])[0]["title"], winner);

    cli(&a, &["restore", &id_a]);
    cli(&a, &["sync-library", folder_a]);
    transfer(&drive_a, &drive_b);
    cli(&b, &["sync-library", folder_b]);
    assert_eq!(cli(&b, &["list", "--archived"]), serde_json::json!([]));
    assert_eq!(cli(&b, &["list"])[0]["title"], winner);
}

#[test]
fn the_synced_entry_launches_with_each_devices_installation_and_saves() {
    use std::path::PathBuf;
    use std::time::{Duration, Instant};

    let a = TempDir::new().unwrap();
    let b = TempDir::new().unwrap();
    let shared = TempDir::new().unwrap();
    let folder = shared.path().to_str().unwrap();
    let system_root = PathBuf::from(std::env::var_os("SystemRoot").unwrap());
    let exe_a = system_root.join("System32/WindowsPowerShell/v1.0/powershell.exe");
    let exe_b = system_root.join("System32/cmd.exe");
    for data in [&a, &b] {
        std::fs::create_dir(data.path().join("saves")).unwrap();
    }
    std::fs::write(a.path().join("saves/progress.txt"), b"A").unwrap();
    std::fs::write(b.path().join("saves/progress.txt"), b"B").unwrap();
    let saves_a = a.path().join("saves");
    let saves_b = b.path().join("saves");
    let id_a = game_id(&cli(
        &a,
        &[
            "add",
            "Local launch",
            exe_a.to_str().unwrap(),
            "--cwd",
            a.path().to_str().unwrap(),
            "--save-dir",
            saves_a.to_str().unwrap(),
            "--arg=-NoProfile",
            "--arg=-Command",
            "--arg=Copy-Item saves/progress.txt launched.txt",
        ],
    ));
    cli(&a, &["sync-library", folder]);
    cli(&b, &["sync-library", folder]);
    let id_b = game_id(&cli(&b, &["list"])[0]);
    cli(
        &b,
        &[
            "edit",
            &id_b,
            "--exe",
            exe_b.to_str().unwrap(),
            "--cwd",
            b.path().to_str().unwrap(),
            "--save-dir",
            saves_b.to_str().unwrap(),
            "--arg=/d",
            "--arg=/c",
            r"--arg=copy saves\progress.txt launched.txt",
        ],
    );
    assert_eq!(cli(&b, &["sync-library", folder])["published"], 0);
    cli(&b, &["edit", &id_b, "--title", "Updated local launch"]);
    cli(&b, &["sync-library", folder]);
    cli(&a, &["sync-library", folder]);

    for (data, id, exe, saves, progress) in [
        (&a, &id_a, &exe_a, &saves_a, b"A"),
        (&b, &id_b, &exe_b, &saves_b, b"B"),
    ] {
        let details = cli(data, &["show", id]);
        assert_eq!(details["title"], "Updated local launch");
        assert_eq!(
            details["installation"]["executable"],
            std::path::absolute(exe).unwrap().to_str().unwrap()
        );
        assert_eq!(
            details["installation"]["save_directory"],
            saves.to_str().unwrap()
        );
        cli(data, &["launch", id]);
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            let sessions = cli(data, &["sessions", id]);
            if sessions[0]["ended_unix_ms"].is_u64() {
                assert_eq!(sessions[0]["exit_code"], 0);
                break;
            }
            assert!(Instant::now() < deadline, "Play session did not finish");
            std::thread::sleep(Duration::from_millis(50));
        }
        assert_eq!(
            std::fs::read(data.path().join("launched.txt")).unwrap(),
            progress
        );
    }
}

fn wait_for_completed_session(data: &TempDir, id: &str) -> Value {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let sessions = cli(data, &["sessions", id]);
        if let Some(session) = sessions.as_array().and_then(|sessions| sessions.first())
            && session["ended_unix_ms"].is_u64()
        {
            return session.clone();
        }
        assert!(Instant::now() < deadline, "Play session did not finish");
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[test]
fn play_sessions_merge_across_devices_once() {
    let a = TempDir::new().unwrap();
    let b = TempDir::new().unwrap();
    let shared = TempDir::new().unwrap();
    let folder = shared.path().to_str().unwrap();
    let id_a = new_installation(&a, "Merged plays", "--arg=exit 0");
    cli(&a, &["sync-library", folder]);
    cli(&b, &["sync-library", folder]);
    let id_b = game_id(&cli(&b, &["list"])[0]);
    setup_installation(&b, &id_b, "--arg=exit 0");

    cli(&a, &["launch", &id_a]);
    let session_a = wait_for_completed_session(&a, &id_a);
    cli(&a, &["sync-library", folder]);
    cli(&b, &["sync-library", folder]);
    // The entry arrived on B first; a later play on A still reaches B.
    let imported = cli(&b, &["sessions", &id_b]);
    assert_eq!(imported.as_array().unwrap().len(), 1);
    assert_eq!(imported[0]["status"], "completed");
    assert_eq!(imported[0]["started_unix_ms"], session_a["started_unix_ms"]);
    assert_eq!(imported[0]["duration_ms"], session_a["duration_ms"]);

    std::thread::sleep(Duration::from_millis(20));
    cli(&b, &["launch", &id_b]);
    let session_b = wait_for_completed_session(&b, &id_b);
    cli(&b, &["sync-library", folder]);
    cli(&a, &["sync-library", folder]);

    let expected_total = session_a["duration_ms"].as_u64().unwrap()
        + session_b["duration_ms"].as_u64().unwrap();
    for (data, id) in [(&a, &id_a), (&b, &id_b)] {
        let sessions = cli(data, &["sessions", id]);
        assert_eq!(sessions.as_array().unwrap().len(), 2);
        let stats = cli(data, &["stats", id]);
        assert_eq!(stats["first_played_unix_ms"], session_a["started_unix_ms"]);
        assert_eq!(stats["last_played_unix_ms"], session_b["started_unix_ms"]);
        assert_eq!(stats["total_played_ms"], expected_total);

        // Exchanging the same files again keeps every session counted once.
        cli(data, &["sync-library", folder]);
        cli(data, &["sync-library", folder]);
        assert_eq!(cli(data, &["sessions", id]).as_array().unwrap().len(), 2);
        assert_eq!(
            cli(data, &["stats", id])["total_played_ms"],
            expected_total
        );
    }
}

#[test]
fn interrupted_sessions_sync_with_their_status_and_duration() {
    let a = TempDir::new().unwrap();
    let b = TempDir::new().unwrap();
    let shared = TempDir::new().unwrap();
    let folder = shared.path().to_str().unwrap();
    let id_a = new_installation(&a, "Interrupted sync", "--arg=exit 0");
    cli(&a, &["sync-library", folder]);
    cli(&b, &["sync-library", folder]);
    let id_b = game_id(&cli(&b, &["list"])[0]);
    setup_installation(&b, &id_b, "--arg=exit 0");

    cli(&a, &["launch", &id_a]);
    let session = wait_for_completed_session(&a, &id_a);
    // Record the session as recovered at its last checkpoint before it is published.
    let database = rusqlite::Connection::open(a.path().join("library.sqlite3")).unwrap();
    let started = session["started_unix_ms"].as_u64().unwrap();
    database
        .execute(
            "UPDATE play_sessions
             SET ended_unix_ms = ?1, duration_ms = 4200, exit_code = NULL, interrupted = 1
             WHERE id = ?2",
            rusqlite::params![started + 4200, session["id"].as_i64().unwrap()],
        )
        .unwrap();
    drop(database);
    cli(&a, &["sync-library", folder]);
    cli(&b, &["sync-library", folder]);

    let imported = cli(&b, &["sessions", &id_b]);
    assert_eq!(imported.as_array().unwrap().len(), 1);
    assert_eq!(imported[0]["status"], "interrupted");
    assert_eq!(imported[0]["duration_ms"], 4200);
    assert!(imported[0]["exit_code"].is_null());
    let stats = cli(&b, &["stats", &id_b]);
    assert_eq!(stats["first_played_unix_ms"], started);
    assert_eq!(stats["last_played_unix_ms"], started);
    assert_eq!(stats["total_played_ms"], 4200);
}

#[test]
fn a_finished_session_publishes_when_drive_is_configured() {
    let a = TempDir::new().unwrap();
    let b = TempDir::new().unwrap();
    let shared = TempDir::new().unwrap();
    let root = shared.path();
    drive(&a, root);
    let id_a = new_installation(&a, "Auto publish", "--arg=exit 0");
    cli(&a, &["drive", "sync"]);
    drive(&b, root);
    cli(&b, &["drive", "sync"]);
    let id_b = game_id(&cli(&b, &["list"])[0]);
    setup_installation(&b, &id_b, "--arg=exit 0");

    cli(&a, &["launch", &id_a]);
    let session = wait_for_completed_session(&a, &id_a);
    // The game exited without another sync command on A.
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        cli(&b, &["drive", "sync"]);
        let imported = cli(&b, &["sessions", &id_b]);
        if let Some(received) = imported.as_array().and_then(|sessions| sessions.first()) {
            assert_eq!(received["status"], "completed");
            assert_eq!(received["started_unix_ms"], session["started_unix_ms"]);
            assert_eq!(received["duration_ms"], session["duration_ms"]);
            break;
        }
        assert!(Instant::now() < deadline, "Session was not published on exit");
        std::thread::sleep(Duration::from_millis(100));
    }
}

#[test]
fn liked_flag_syncs_bidirectionally_and_accepts_legacy_entry_json() {
    let a = TempDir::new().unwrap();
    let b = TempDir::new().unwrap();
    let shared = TempDir::new().unwrap();
    let folder = shared.path();

    let mut lib_a = game_launcher::Library::open(a.path()).unwrap();
    let mut lib_b = game_launcher::Library::open(b.path()).unwrap();
    let game_a = lib_a
        .add(
            "Synced Like".into(),
            game_launcher::Installation {
                executable: cmd_exe(),
                args: vec![],
                working_directory: None,
                save_directory: None,
            },
            None,
        )
        .unwrap();

    lib_a.set_liked(game_a.id, true).unwrap();
    lib_a.sync_entries(folder).unwrap();
    lib_b.sync_entries(folder).unwrap();

    let overviews_b = lib_b.browse_overview(false).unwrap();
    assert_eq!(overviews_b.len(), 1);
    assert!(overviews_b[0].liked);
    let id_b = overviews_b[0].game.id;

    // Unlike on B and sync back to A.
    lib_b.set_liked(id_b, false).unwrap();
    lib_b.sync_entries(folder).unwrap();
    lib_a.sync_entries(folder).unwrap();
    assert!(!lib_a.browse_overview(false).unwrap()[0].liked);

    // Import a legacy entry JSON that omits the `liked` field.
    let legacy_entry_id = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
    let legacy_change_id = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
    let exchange = folder.join("game-launcher-library-v1");
    fs::write(
        exchange.join(format!("{legacy_entry_id}.1.{legacy_change_id}.json")),
        r#"{"title":"Legacy Entry","cover":null,"archived":false}"#,
    )
    .unwrap();
    lib_b.sync_entries(folder).unwrap();
    let legacy_game = lib_b
        .browse_overview(false)
        .unwrap()
        .into_iter()
        .find(|entry| entry.game.title == "Legacy Entry")
        .expect("legacy entry imported");
    assert!(!legacy_game.liked);

    // Mixed-version UPDATE: a legacy (v20) client edits a liked entry and publishes a higher
    // revision without the `liked` field; receiving it must keep `liked == true`.
    lib_a.set_liked(game_a.id, true).unwrap();
    lib_a.sync_entries(folder).unwrap();
    let entry_id_a = lib_a.shared_entry_id(game_a.id).unwrap();
    let next_rev = {
        let conn = rusqlite::Connection::open(a.path().join("library.sqlite3")).unwrap();
        let current_rev: i64 = conn
            .query_row(
                "SELECT revision FROM entry_revisions WHERE game_id = ?1",
                [game_a.id],
                |row| row.get(0),
            )
            .unwrap();
        current_rev + 1
    };
    fs::write(
        exchange.join(format!("{entry_id_a}.{next_rev}.cccccccccccccccccccccccccccccccc.json")),
        r#"{"title":"Renamed By Legacy","cover":null,"archived":false}"#,
    )
    .unwrap();
    lib_a.sync_entries(folder).unwrap();
    let updated_a = lib_a
        .browse_overview(false)
        .unwrap()
        .into_iter()
        .find(|entry| entry.game.id == game_a.id)
        .unwrap();
    assert_eq!(updated_a.game.title, "Renamed By Legacy");
    assert!(updated_a.liked);
}

#[test]
fn associating_entries_preserves_liked_and_syncs_target_revision() {
    let a = TempDir::new().unwrap();
    let b = TempDir::new().unwrap();
    let drive_root = TempDir::new().unwrap();
    let shared_dir = drive_root.path().join("GameLauncher");
    fs::create_dir_all(&shared_dir).unwrap();

    let mut lib_a = game_launcher::Library::open(a.path()).unwrap();
    lib_a.configure_drive(Some(drive_root.path().to_path_buf())).unwrap();
    let mut lib_b = game_launcher::Library::open(b.path()).unwrap();
    lib_b.configure_drive(Some(drive_root.path().to_path_buf())).unwrap();

    let source = lib_a
        .add(
            "Source Liked".into(),
            game_launcher::Installation {
                executable: cmd_exe(),
                args: vec![],
                working_directory: None,
                save_directory: None,
            },
            None,
        )
        .unwrap();
    let target = lib_a
        .add(
            "Target Unliked".into(),
            game_launcher::Installation {
                executable: cmd_exe(),
                args: vec![],
                working_directory: None,
                save_directory: None,
            },
            None,
        )
        .unwrap();
    lib_a.set_liked(source.id, true).unwrap();
    lib_a.sync_entries(&shared_dir).unwrap();
    lib_b.sync_entries(&shared_dir).unwrap();

    let target_before = lib_b
        .browse_overview(false)
        .unwrap()
        .into_iter()
        .find(|entry| entry.game.title == "Target Unliked")
        .unwrap();
    assert!(!target_before.liked);

    game_launcher::associate_game(
        a.path(),
        source.id,
        target.id,
        Some(game_launcher::InstallationChoice::Target),
    )
    .unwrap();
    let lib_a = game_launcher::Library::open(a.path()).unwrap();
    let merged_target = lib_a
        .browse_overview(false)
        .unwrap()
        .into_iter()
        .find(|entry| entry.game.id == target.id)
        .unwrap();
    assert!(merged_target.liked);

    let mut lib_a = lib_a;
    lib_a.sync_entries(&shared_dir).unwrap();
    lib_b.sync_entries(&shared_dir).unwrap();
    let synced_target = lib_b
        .browse_overview(false)
        .unwrap()
        .into_iter()
        .find(|entry| entry.game.title == "Target Unliked")
        .unwrap();
    assert!(synced_target.liked);
}
