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
    assert_eq!(json(invoke(&data, &["list"])), serde_json::json!([]));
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
        assert!(active[0]["ended_unix_ms"].is_null());
        assert_already_running(invoke(&data, &["launch", &id]));
        assert_eq!(json(invoke(&data, &["stats", &id])), previous_stats);

        let idle_time = Duration::from_millis(250);
        std::thread::sleep(idle_time);
        let sessions = finish_game(&data, &id, &cwd);
        let completed = &sessions[0];
        let duration = completed["duration_ms"].as_u64().unwrap();
        assert_eq!(completed["id"], receipt["session_id"]);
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
