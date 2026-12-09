#![cfg(windows)]

use serde_json::Value;
use std::process::{Command, Output};
use tempfile::TempDir;

const CLI: &str = env!("CARGO_BIN_EXE_game-launcher");

fn invoke(data: &TempDir, args: &[&str]) -> Output {
    Command::new(CLI)
        .env("GAME_LAUNCHER_DATA_DIR", data.path())
        .args(args)
        .output()
        .unwrap()
}

fn json(output: Output) -> Value {
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    serde_json::from_slice(&output.stdout).unwrap()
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
}

#[test]
fn launch_returns_while_the_game_is_running_and_saves_its_session_after_exit() {
    use std::time::{Duration, Instant};

    let data = TempDir::new().unwrap();
    let powershell = std::path::PathBuf::from(std::env::var_os("SystemRoot").unwrap())
        .join("System32/WindowsPowerShell/v1.0/powershell.exe");
    let game = json(invoke(
        &data,
        &[
            "add",
            "Process fixture",
            powershell.to_str().unwrap(),
            "--arg=-NoProfile",
            "--arg=-Command",
            "--arg=Start-Sleep -Seconds 3",
        ],
    ));
    let id = game["id"].as_i64().unwrap().to_string();

    let receipt = json(invoke(&data, &["launch", &id]));
    let active = json(invoke(&data, &["sessions", &id]));
    assert_eq!(active[0]["id"], receipt["session_id"]);
    assert_eq!(active[0]["game_pid"], receipt["game_pid"]);
    assert_eq!(active[0]["worker_pid"], receipt["worker_pid"]);
    assert!(active[0]["ended_unix_ms"].is_null());
    assert!(!invoke(&data, &["launch", &id]).status.success());

    let deadline = Instant::now() + Duration::from_secs(15);
    loop {
        let sessions = json(invoke(&data, &["sessions", &id]));
        if let Some(duration) = sessions[0]["duration_ms"].as_u64() {
            assert_eq!(sessions[0]["id"], receipt["session_id"]);
            assert_eq!(sessions[0]["exit_code"], 0);
            assert!(duration >= 3_000);
            assert_eq!(sessions.as_array().unwrap().len(), 1);
            break;
        }
        assert!(Instant::now() < deadline, "Play session did not finish");
        std::thread::sleep(Duration::from_millis(100));
    }
}
