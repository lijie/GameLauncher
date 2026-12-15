#![cfg(windows)]
//! Orchestrating a game with an external tool through the gated test entry.
//! The fake tool logs its own start and close events, independent of the launcher.
use game_launcher::{
    Library,
    packages::validate_package,
    tools::{RunEnd, RunOutcome, Timing, ToolRun},
};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::time::{Duration, Instant};
use std::{fs, thread};
use tempfile::TempDir;

const CLI: &str = env!("CARGO_BIN_EXE_game-launcher");
const FAKE_TOOL: &str = env!("CARGO_BIN_EXE_game-launcher-fake-tool");

struct Fixture {
    data: TempDir,
    log: PathBuf,
    game_dir: PathBuf,
    game: String,
}

impl Fixture {
    fn new() -> Self {
        let data = TempDir::new().unwrap();
        let log = data.path().join("tool log");
        let game_dir = data.path().join("游戏 目录");
        fs::create_dir_all(&log).unwrap();
        fs::create_dir_all(&game_dir).unwrap();
        let mut fixture = Self { data, log, game_dir, game: String::new() };
        fixture.game = fixture.add_game(&powershell(), &[
            "-NoProfile",
            "-Command",
            "Add-Content -LiteralPath started.txt -Value $PID; \
             for ($i = 0; $i -lt 800; $i++) { \
             if (Test-Path -LiteralPath 'finish.txt') { exit 0 }; \
             Start-Sleep -Milliseconds 50 }; exit 1",
        ]);
        fixture
    }

    fn add_game(&self, exe: &Path, args: &[&str]) -> String {
        let mut command = vec![
            "add".to_owned(),
            "工具测试游戏".to_owned(),
            exe.to_str().unwrap().to_owned(),
            "--cwd".to_owned(),
            self.game_dir.to_str().unwrap().to_owned(),
        ];
        command.extend(args.iter().map(|a| format!("--arg={a}")));
        let args: Vec<&str> = command.iter().map(String::as_str).collect();
        json(self.run(&args, "exit"))["id"].as_i64().unwrap().to_string()
    }

    fn run(&self, args: &[&str], mode: &str) -> Output {
        Command::new(CLI)
            .env("GAME_LAUNCHER_DATA_DIR", self.data.path())
            .env("GAME_LAUNCHER_TOOL_TEST", "1")
            .env("FAKE_TOOL_LOG", &self.log)
            .env("FAKE_TOOL_MODE", mode)
            .args(args)
            .output()
            .unwrap()
    }

    fn library(&self) -> Library {
        Library::open(self.data.path()).unwrap()
    }

    /// A trusted trainer package whose entry is the fake tool.
    fn trainer(&self, timing: Timing) -> (String, String) {
        let source = self.data.path().join("Trainer 源");
        fs::create_dir_all(&source).unwrap();
        fs::copy(FAKE_TOOL, source.join("trainer.exe")).unwrap();
        fs::write(source.join("data.ini"), "a=1").unwrap();
        let mut db = self.library();
        let id = db.import_package(&validate_package(&source, Some("trainer.exe")).unwrap()).unwrap();
        let version = db.cheat_versions(&id).unwrap().remove(0).id;
        trust(&db, &id, &version);
        db.set_trainer_timing(&id, timing).unwrap();
        (id, version)
    }

    fn launch(&self, tool: &(String, String), mode: &str) -> Output {
        self.run(&["launch", &self.game, "--tool", &tool.0, "--tool-version", &tool.1], mode)
    }

    fn finish_game(&self) -> Value {
        fs::write(self.game_dir.join("finish.txt"), []).unwrap();
        wait_for("the play session to finish", || {
            let sessions = json(self.run(&["sessions", &self.game], "exit"));
            sessions[0]["ended_unix_ms"].is_u64().then_some(sessions)
        })
    }

    fn game_starts(&self) -> usize {
        fs::read_to_string(self.game_dir.join("started.txt"))
            .map_or(0, |text| text.lines().count())
    }

    /// PIDs of fake tools that logged `event`.
    fn events(&self, event: &str) -> Vec<u32> {
        let prefix = format!("{event}-");
        fs::read_dir(&self.log)
            .unwrap()
            .filter_map(|e| e.unwrap().file_name().into_string().ok())
            .filter_map(|name| name.strip_prefix(&prefix)?.parse().ok())
            .collect()
    }

    fn runs(&self) -> Vec<ToolRun> {
        self.library().tool_runs(self.game.parse().unwrap()).unwrap()
    }

    fn wait_for_run_end(&self) -> Vec<ToolRun> {
        wait_for("the tool run to end", || {
            let runs = self.runs();
            runs.iter().all(|r| r.end.is_some()).then_some(runs)
        })
    }
}

impl Drop for Fixture {
    /// Even after a failed assertion, close the fake tools this test started.
    fn drop(&mut self) {
        for pid in self.events("started") {
            if process_alive(pid) {
                kill(pid);
            }
        }
    }
}

fn powershell() -> PathBuf {
    PathBuf::from(std::env::var_os("SystemRoot").unwrap())
        .join("System32/WindowsPowerShell/v1.0/powershell.exe")
}

fn trust(db: &Library, id: &str, version: &str) {
    let copy = db.create_runtime_copy(id, version).unwrap();
    let fingerprint = db.review_copy(&copy).unwrap().fingerprint;
    db.confirm_copy(&copy, &fingerprint).unwrap();
}

fn json(output: Output) -> Value {
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    serde_json::from_slice(&output.stdout).unwrap()
}

fn failure(output: Output) -> String {
    assert!(!output.status.success(), "{}", String::from_utf8_lossy(&output.stdout));
    String::from_utf8_lossy(&output.stderr).into_owned()
}

fn wait_for<T>(what: &str, mut check: impl FnMut() -> Option<T>) -> T {
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        if let Some(value) = check() {
            return value;
        }
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        thread::sleep(Duration::from_millis(100));
    }
}

fn process_alive(pid: u32) -> bool {
    let output = Command::new("tasklist")
        .args(["/FI", &format!("PID eq {pid}"), "/NH", "/FO", "CSV"])
        .output()
        .unwrap();
    String::from_utf8_lossy(&output.stdout).contains(&format!("\"{pid}\""))
}

#[test]
fn a_trainer_opened_after_the_game_is_closed_normally_when_the_game_exits() {
    let fixture = Fixture::new();
    let trainer = fixture.trainer(Timing::AfterGame);
    let receipt = json(fixture.launch(&trainer, "window"));
    assert_eq!(receipt["tools"][0]["state"], "opened", "{receipt}");
    let tool_pid = receipt["tools"][0]["pid"].as_u64().unwrap() as u32;
    wait_for("the trainer window", || fixture.events("window").contains(&tool_pid).then_some(()));
    let started = fs::read_to_string(fixture.log.join(format!("started-{tool_pid}"))).unwrap();
    assert!(!started.contains(fixture.data.path().join("Trainer 源").to_str().unwrap()),
        "the trainer runs from a runtime copy, not the import source: {started}");

    let sessions = fixture.finish_game();
    assert_eq!(sessions[0]["game_pid"], receipt["game_pid"]);
    assert_eq!(sessions[0]["status"], "completed");
    let runs = fixture.wait_for_run_end();
    assert_eq!(runs.len(), 1);
    assert_eq!(runs[0].session_id, receipt["session_id"].as_i64());
    assert_eq!(runs[0].outcome, RunOutcome::Opened);
    assert_eq!(runs[0].end, Some(RunEnd::Closed));
    assert_eq!(fixture.events("closed"), [tool_pid]);
    assert_eq!(fixture.game_starts(), 1);
}

fn kill(pid: u32) {
    // Only the test's own fake tool, standing in for the player closing it.
    Command::new("taskkill").args(["/PID", &pid.to_string(), "/F"]).output().unwrap();
}

#[test]
fn a_tool_that_exits_first_leaves_the_session_to_the_game() {
    let fixture = Fixture::new();
    let trainer = fixture.trainer(Timing::AfterGame);
    let receipt = json(fixture.launch(&trainer, "exit"));
    let tool_pid = receipt["tools"][0]["pid"].as_u64().unwrap() as u32;
    wait_for("the tool to exit", || (!process_alive(tool_pid)).then_some(()));
    let active = json(fixture.run(&["sessions", &fixture.game], "exit"));
    assert_eq!(active[0]["status"], "active", "the game keeps its session after the tool exits");

    thread::sleep(Duration::from_millis(1500));
    let sessions = fixture.finish_game();
    assert!(sessions[0]["duration_ms"].as_u64().unwrap() >= 1500);
    let runs = fixture.wait_for_run_end();
    assert_eq!(runs[0].end, Some(RunEnd::ExitedFirst));
    assert!(fixture.events("closed").is_empty());
    assert_eq!(fixture.game_starts(), 1);
}

#[test]
fn a_tool_kept_open_at_its_unsaved_prompt_is_never_forced_and_does_not_hold_the_game() {
    let fixture = Fixture::new();
    let trainer = fixture.trainer(Timing::AfterGame);
    fs::write(fixture.log.join("dirty"), []).unwrap();
    let receipt = json(fixture.launch(&trainer, "window"));
    let tool_pid = receipt["tools"][0]["pid"].as_u64().unwrap() as u32;
    wait_for("the trainer window", || fixture.events("window").contains(&tool_pid).then_some(()));
    let started = fs::read_to_string(fixture.log.join(format!("started-{tool_pid}"))).unwrap();
    let copy = PathBuf::from(started.lines().next().unwrap());
    assert!(copy.exists());

    let sessions = fixture.finish_game();
    assert_eq!(sessions[0]["status"], "completed");
    let runs = fixture.wait_for_run_end();
    assert_eq!(runs[0].end, Some(RunEnd::KeptOpen));
    assert_eq!(fixture.events("refused"), [tool_pid]);
    assert!(process_alive(tool_pid), "the tool stays open after its prompt was cancelled");
    assert!(copy.exists(), "the runtime copy lives as long as the tool");

    // The game is free again: a plain launch starts it once more.
    fs::remove_file(fixture.game_dir.join("finish.txt")).unwrap();
    json(fixture.run(&["launch", &fixture.game], "exit"));
    fixture.finish_game();
    assert_eq!(fixture.game_starts(), 2);

    kill(tool_pid);
    wait_for("the runtime copy to be removed", || (!copy.exists()).then_some(()));
}

#[test]
fn an_instance_the_session_did_not_start_is_left_alone() {
    let fixture = Fixture::new();
    let trainer = fixture.trainer(Timing::AfterGame);
    let existing = Command::new(FAKE_TOOL)
        .env("FAKE_TOOL_LOG", &fixture.log)
        .env("FAKE_TOOL_MODE", "window")
        .spawn()
        .unwrap();
    let existing = existing.id();
    wait_for("the existing window", || fixture.events("window").contains(&existing).then_some(()));

    let receipt = json(fixture.launch(&trainer, "window"));
    let tool_pid = receipt["tools"][0]["pid"].as_u64().unwrap() as u32;
    assert_ne!(tool_pid, existing, "the session starts its own instance");
    fixture.finish_game();
    fixture.wait_for_run_end();
    assert_eq!(fixture.events("closed"), [tool_pid]);
    assert!(process_alive(existing), "an instance of the same program is not closed");
    kill(existing);
}

#[test]
fn a_delayed_tool_is_cancelled_when_the_game_exits_first() {
    let fixture = Fixture::new();
    let trainer = fixture.trainer(Timing::Delay { seconds: 30 });
    let receipt = json(fixture.launch(&trainer, "window"));
    assert_eq!(receipt["tools"][0]["state"], "scheduled");
    fixture.finish_game();
    let runs = wait_for("the cancellation", || {
        let runs = fixture.runs();
        (!runs.is_empty()).then_some(runs)
    });
    assert_eq!(runs[0].outcome, RunOutcome::Cancelled);
    assert_eq!(runs[0].session_id, receipt["session_id"].as_i64());
    assert!(fixture.events("started").is_empty(), "the tool never opened");
}

#[test]
fn a_delayed_tool_opens_while_the_game_runs() {
    let fixture = Fixture::new();
    let trainer = fixture.trainer(Timing::Delay { seconds: 1 });
    let launched = Instant::now();
    json(fixture.launch(&trainer, "window"));
    let pid = wait_for("the delayed tool", || fixture.events("window").first().copied());
    assert!(launched.elapsed() >= Duration::from_secs(1));
    fixture.finish_game();
    let runs = fixture.wait_for_run_end();
    assert_eq!((runs[0].outcome, runs[0].end), (RunOutcome::Opened, Some(RunEnd::Closed)));
    assert_eq!(fixture.events("closed"), [pid]);
}

#[test]
fn a_tool_opened_before_a_game_that_fails_to_start_is_closed() {
    let mut fixture = Fixture::new();
    let game_exe = fixture.data.path().join("missing game.exe");
    fs::copy(powershell(), &game_exe).unwrap();
    fixture.game = fixture.add_game(&game_exe, &[]);
    fs::remove_file(&game_exe).unwrap();
    let trainer = fixture.trainer(Timing::BeforeGame);

    failure(fixture.launch(&trainer, "window"));
    let runs = fixture.wait_for_run_end();
    assert_eq!(runs.len(), 1);
    assert_eq!(runs[0].session_id, None);
    assert_eq!(runs[0].end, Some(RunEnd::Closed));
    assert_eq!(fixture.events("closed").len(), 1);
    assert_eq!(json(fixture.run(&["sessions", &fixture.game], "exit")), serde_json::json!([]));
}

#[test]
fn a_blocked_tool_starts_nothing_and_offers_a_normal_launch() {
    let fixture = Fixture::new();
    let (id, version) = fixture.trainer(Timing::BeforeGame);
    let db = fixture.library();
    let copy = db.create_runtime_copy(&id, &version).unwrap();
    db.revoke_trust(&db.review_copy(&copy).unwrap().fingerprint).unwrap();
    drop(db);

    let message = failure(fixture.launch(&(id, version), "window"));
    assert!(message.contains("尚未在本机确认") && message.contains("正常启动"), "{message}");
    assert_eq!(fixture.game_starts(), 0);
    assert!(fixture.events("started").is_empty());
    assert_eq!(json(fixture.run(&["sessions", &fixture.game], "exit")), serde_json::json!([]));

    json(fixture.run(&["launch", &fixture.game], "exit"));
    fixture.finish_game();
    assert_eq!(fixture.game_starts(), 1);
}

#[test]
fn a_running_game_is_never_started_again_and_can_open_a_tool_on_its_own() {
    let fixture = Fixture::new();
    let trainer = fixture.trainer(Timing::Manual);
    let receipt = json(fixture.launch(&trainer, "window"));
    assert_eq!(receipt["tools"][0]["state"], "manual");
    assert!(fixture.events("started").is_empty());

    let message = failure(fixture.launch(&trainer, "window"));
    assert!(message.contains("游戏正在运行"), "{message}");
    let status = json(fixture.run(&["open-tool", &fixture.game, &trainer.0, &trainer.1], "window"));
    assert_eq!(status["state"], "opened");
    assert!(status["message"].as_str().unwrap().contains("无法安全备份"));
    let pid = status["pid"].as_u64().unwrap() as u32;
    wait_for("the tool window", || fixture.events("window").contains(&pid).then_some(()));

    let sessions = fixture.finish_game();
    assert_eq!(sessions.as_array().unwrap().len(), 1);
    let runs = fixture.wait_for_run_end();
    assert_eq!(runs.len(), 1);
    assert!(runs[0].while_running);
    assert_eq!(runs[0].session_id, receipt["session_id"].as_i64());
    assert_eq!(runs[0].end, Some(RunEnd::Closed));
    assert_eq!(fixture.game_starts(), 1);
}

#[test]
fn opening_a_tool_needs_a_running_game() {
    let fixture = Fixture::new();
    let trainer = fixture.trainer(Timing::Manual);
    let output = fixture.run(&["open-tool", &fixture.game, &trainer.0, &trainer.1], "window");
    let message = failure(output);
    assert!(message.contains("游戏未在运行"), "{message}");
    assert!(fixture.events("started").is_empty());
}

#[test]
fn the_tool_entry_stays_closed_outside_tests() {
    let fixture = Fixture::new();
    let trainer = fixture.trainer(Timing::AfterGame);
    let output = Command::new(CLI)
        .env("GAME_LAUNCHER_DATA_DIR", fixture.data.path())
        .args(["launch", &fixture.game, "--tool", &trainer.0, "--tool-version", &trainer.1])
        .output()
        .unwrap();
    assert!(failure(output).contains("尚未开放"));
    assert_eq!(fixture.game_starts(), 0);
}

#[test]
fn a_table_opens_in_the_chosen_engine_after_the_game_or_blocks_without_one() {
    let fixture = Fixture::new();
    let table = fixture.data.path().join("测试 D.ct");
    fs::write(&table, "<CheatTable/>").unwrap();
    let mut db = fixture.library();
    let id = db.import_package(&validate_package(&table, None).unwrap()).unwrap();
    let version = db.cheat_versions(&id).unwrap().remove(0).id;
    trust(&db, &id, &version);
    let engine = fixture.data.path().join("便携 CE").join("cheatengine-x86_64.exe");
    fs::create_dir_all(engine.parent().unwrap()).unwrap();
    fs::copy(FAKE_TOOL, &engine).unwrap();
    db.choose_cheat_engine(Some(&engine)).unwrap();
    drop(db);
    let tool = (id, version);

    let receipt = json(fixture.launch(&tool, "window"));
    let pid = receipt["tools"][0]["pid"].as_u64().unwrap() as u32;
    let started = wait_for("the engine to start", || {
        fs::read_to_string(fixture.log.join(format!("started-{pid}"))).ok()
    });
    let lines: Vec<&str> = started.lines().collect();
    assert_eq!(lines[0], engine.parent().unwrap().to_str().unwrap());
    assert_eq!(lines.len(), 2, "the table is the only argument: {started}");
    assert!(lines[1].ends_with("测试 D.ct") && lines[1] != table.to_str().unwrap());
    fixture.finish_game();
    assert_eq!(fixture.wait_for_run_end()[0].end, Some(RunEnd::Closed));

    fs::remove_file(&engine).unwrap();
    fs::remove_file(fixture.game_dir.join("finish.txt")).unwrap();
    let message = failure(fixture.launch(&tool, "window"));
    assert!(message.contains("CE 路径已失效"), "{message}");
    assert_eq!(fixture.game_starts(), 1);
}

#[test]
fn progress_is_saved_when_the_game_exits_even_while_its_tool_stays_open() {
    let fixture = Fixture::new();
    let saves = fixture.data.path().join("本机存档");
    let sync = fixture.data.path().join("Drive/工具测试");
    fs::create_dir_all(&saves).unwrap();
    fs::create_dir_all(&sync).unwrap();
    fs::write(saves.join("progress.dat"), "before").unwrap();
    json(fixture.run(&["edit", &fixture.game, "--save-dir", saves.to_str().unwrap()], "exit"));
    json(fixture.run(&["saves", "configure", &fixture.game, sync.to_str().unwrap()], "exit"));
    let trainer = fixture.trainer(Timing::AfterGame);
    fs::write(fixture.log.join("dirty"), []).unwrap();

    let receipt = json(fixture.launch(&trainer, "window"));
    let tool_pid = receipt["tools"][0]["pid"].as_u64().unwrap() as u32;
    fs::write(saves.join("progress.dat"), "played with the tool").unwrap();
    fixture.finish_game();
    let versions = wait_for("the save version", || {
        let versions = json(fixture.run(&["saves", "list", &fixture.game], "exit"));
        (!versions.as_array().unwrap().is_empty()).then_some(versions)
    });
    assert_eq!(versions.as_array().unwrap().len(), 1);
    assert_eq!(fixture.wait_for_run_end()[0].end, Some(RunEnd::KeptOpen));
    assert!(process_alive(tool_pid), "saving did not wait for the tool to close");
}
