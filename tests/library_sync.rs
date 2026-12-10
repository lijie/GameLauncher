#![cfg(windows)]

use serde_json::Value;
use std::process::Command;
use tempfile::TempDir;

fn cli(data: &TempDir, args: &[&str]) -> Value {
    let output = Command::new(env!("CARGO_BIN_EXE_game-launcher"))
        .env("GAME_LAUNCHER_DATA_DIR", data.path())
        .args(args)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    serde_json::from_slice(&output.stdout).unwrap()
}

fn game_id(game: &Value) -> String {
    game["id"].as_i64().unwrap().to_string()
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
    cli(&b, &["add", "Other game", "other.exe"]);

    cli(&a, &["sync-library", folder]);
    cli(&b, &["sync-library", folder]);
    let imported = cli(&b, &["list", "--search", "Shared game"]);
    let id_b = game_id(&imported[0]);
    assert_eq!(imported[0]["has_cover"], true);
    assert_ne!(id_a, id_b);
    assert_eq!(cli(&b, &["show", &id_b])["installation"], Value::Null);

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
