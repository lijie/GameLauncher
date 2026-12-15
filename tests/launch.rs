#![cfg(windows)]
//! Stage 04: the protected cheat launch opened to players, its local preference,
//! fallbacks and the history that ties a session to its restore point, tools and save.
use game_launcher::{
    Library,
    catalog::{Kind, Scope, TextEntry},
    packages::{Revision, validate_package, validate_text},
    tools::{RunOutcome, Timing},
};
use serde_json::Value;
use std::path::PathBuf;
use std::process::{Command, Output};
use std::time::{Duration, Instant};
use std::{fs, thread};
use tempfile::TempDir;

const CLI: &str = env!("CARGO_BIN_EXE_game-launcher");
const FAKE_TOOL: &str = env!("CARGO_BIN_EXE_game-launcher-fake-tool");

struct Fixture {
    data: TempDir,
    _drive: TempDir,
    saves: PathBuf,
    log: PathBuf,
    game: String,
}

impl Fixture {
    /// A game that runs until `finish.txt` appears, with a local save and a Drive root.
    fn new() -> Self {
        let data = TempDir::new().unwrap();
        let drive = TempDir::new().unwrap();
        let saves = data.path().join("本机存档");
        let log = data.path().join("tool log");
        fs::create_dir_all(&saves).unwrap();
        fs::create_dir_all(&log).unwrap();
        fs::write(saves.join("progress.txt"), "one").unwrap();
        let mut fixture = Self { data, _drive: drive, saves, log, game: String::new() };
        json(fixture.run(&["drive", "configure", fixture._drive.path().to_str().unwrap()], "exit"));
        let powershell = PathBuf::from(std::env::var_os("SystemRoot").unwrap())
            .join("System32/WindowsPowerShell/v1.0/powershell.exe");
        let script = "for ($i = 0; $i -lt 800; $i++) { \
             if (Test-Path -LiteralPath 'finish.txt') { exit 0 }; \
             Start-Sleep -Milliseconds 50 }; exit 1";
        let added = json(fixture.run(
            &[
                "add",
                "启动测试游戏",
                powershell.to_str().unwrap(),
                "--cwd",
                fixture.data.path().to_str().unwrap(),
                "--save-dir",
                fixture.saves.to_str().unwrap(),
                "--arg=-NoProfile",
                "--arg=-Command",
                &format!("--arg={script}"),
            ],
            "exit",
        ));
        fixture.game = added["id"].as_i64().unwrap().to_string();
        fixture
    }

    fn id(&self) -> i64 {
        self.game.parse().unwrap()
    }

    fn run(&self, args: &[&str], mode: &str) -> Output {
        Command::new(CLI)
            .env("GAME_LAUNCHER_DATA_DIR", self.data.path())
            .env("FAKE_TOOL_LOG", &self.log)
            .env("FAKE_TOOL_MODE", mode)
            .args(args)
            .output()
            .unwrap()
    }

    fn library(&self) -> Library {
        Library::open(self.data.path()).unwrap()
    }

    /// A trainer whose entry is the fake tool, associated with the game.
    fn trainer(&self, trusted: bool) -> (String, String) {
        let source = self.data.path().join("Trainer 源");
        fs::create_dir_all(&source).unwrap();
        fs::copy(FAKE_TOOL, source.join("trainer.exe")).unwrap();
        let mut db = self.library();
        let mut package = validate_package(&source, Some("trainer.exe")).unwrap();
        let mut revision = Revision::from(&package);
        revision.release = "1.2".into();
        package.revise(revision).unwrap();
        package.retarget(Some(self.id()), None);
        let id = db.import_package(&package).unwrap();
        let version = db.cheat_versions(&id).unwrap().remove(0).id;
        if trusted {
            let copy = db.create_runtime_copy(&id, &version).unwrap();
            let fingerprint = db.review_copy(&copy).unwrap().fingerprint;
            db.confirm_copy(&copy, &fingerprint).unwrap();
        }
        db.set_trainer_timing(&id, Timing::AfterGame).unwrap();
        (id, version)
    }

    fn launch(&self, tool: &(String, String), mode: &str) -> Output {
        self.run(&["launch", &self.game, "--tool", &tool.0, "--tool-version", &tool.1], mode)
    }

    fn sessions(&self) -> Value {
        json(self.run(&["sessions", &self.game], "exit"))
    }

    fn finish_game(&self) -> Value {
        fs::write(self.data.path().join("finish.txt"), []).unwrap();
        let sessions = wait_for("the play session to finish", || {
            let sessions = self.sessions();
            sessions[0]["ended_unix_ms"].is_u64().then_some(sessions)
        });
        fs::remove_file(self.data.path().join("finish.txt")).unwrap();
        sessions
    }

    fn started_tools(&self) -> usize {
        fs::read_dir(&self.log)
            .unwrap()
            .filter(|e| e.as_ref().unwrap().file_name().to_string_lossy().starts_with("started-"))
            .count()
    }
}

impl Drop for Fixture {
    /// Close any fake tool still open after a failed assertion.
    fn drop(&mut self) {
        let _ = fs::write(self.data.path().join("finish.txt"), []);
        for entry in fs::read_dir(&self.log).into_iter().flatten().flatten() {
            if let Some(pid) = entry.file_name().to_string_lossy().strip_prefix("started-") {
                let _ = Command::new("taskkill").args(["/PID", pid, "/F"]).output();
            }
        }
    }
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

fn is_blocked_with_normal_fallback(message: &str, reason: &str) {
    assert!(message.contains(reason), "{message}");
    assert!(message.contains("正常启动"), "{message}");
}

#[test]
fn a_game_launches_normally_until_the_player_chooses_always_on_this_device() {
    let fixture = Fixture::new();
    let tool = fixture.trainer(true);
    let mut db = fixture.library();

    // Without a default the plan says why; the first launch is a normal one.
    let plan = db.cheat_plan(fixture.id()).unwrap();
    assert!(!plan.always);
    assert!(plan.tool.is_none());
    assert!(plan.reason.unwrap().contains("默认"));

    db.set_cheat_default(fixture.id(), Scope::Shared, Some(&tool.1)).unwrap();
    let plan = db.cheat_plan(fixture.id()).unwrap();
    let planned = plan.tool.expect("the shared default is runnable");
    assert_eq!((planned.resource.as_str(), planned.version.as_str()), (tool.0.as_str(), tool.1.as_str()));
    assert_eq!(planned.kind, Kind::Trainer);
    assert_eq!(planned.timing, Timing::AfterGame);
    assert!(!plan.always, "choosing a default does not change how the game launches");

    // An occasional cheat launch leaves the preference alone.
    json(fixture.launch(&tool, "window"));
    fixture.finish_game();
    assert!(!fixture.library().cheat_plan(fixture.id()).unwrap().always);

    db.set_cheat_preference(fixture.id(), true).unwrap();
    assert!(db.cheat_plan(fixture.id()).unwrap().always);
    db.set_cheat_preference(fixture.id(), false).unwrap();
    assert!(!db.cheat_plan(fixture.id()).unwrap().always);
}

#[test]
fn a_default_that_cannot_run_is_explained_instead_of_planned() {
    let fixture = Fixture::new();
    let mut db = fixture.library();
    let entry = TextEntry {
        category: String::new(),
        name: "金钱".into(),
        content: "money 999".into(),
        usage: String::new(),
    };
    let mut text = validate_text("秘籍", vec![entry]).unwrap();
    text.retarget(Some(fixture.id()), None);
    let resource = db.import_package(&text).unwrap();
    let version = db.cheat_versions(&resource).unwrap().remove(0).id;
    db.set_cheat_default(fixture.id(), Scope::Local, Some(&version)).unwrap();
    let plan = db.cheat_plan(fixture.id()).unwrap();
    assert!(plan.tool.is_none());
    assert!(plan.reason.unwrap().contains("文本秘籍"));
}

#[test]
fn history_ties_a_cheat_session_to_its_restore_point_opened_tool_and_exit_save() {
    let fixture = Fixture::new();
    let tool = fixture.trainer(true);
    let receipt = json(fixture.launch(&tool, "window"));
    let restore = receipt["restore_point"]["version"]["id"].as_str().unwrap().to_owned();
    let sessions = fixture.finish_game();
    assert_eq!(sessions.as_array().unwrap().len(), 1, "the session is counted once");

    let history = wait_for("the exit save to be linked", || {
        let history = fixture.library().cheat_history(fixture.id()).unwrap();
        history.first().is_some_and(|h| h.exit_save.is_some()).then_some(history)
    });
    assert_eq!(history.len(), 1);
    let entry = &history[0];
    assert_eq!(entry.session_id, receipt["session_id"].as_i64());
    assert_eq!(entry.restore_point.as_deref(), Some(restore.as_str()));
    assert_ne!(entry.exit_save, entry.restore_point);
    assert!(entry.duration_ms.is_some());
    assert_eq!(entry.runs.len(), 1);
    let run = &entry.runs[0];
    assert_eq!(run.outcome, RunOutcome::Opened);
    assert_eq!((run.resource_id.as_str(), run.version_id.as_str()), (tool.0.as_str(), tool.1.as_str()));
    assert_eq!(run.name, "Trainer 源");
    assert_eq!(run.release.as_deref(), Some("1.2"), "the version label is kept as a snapshot");

    // A normal session never shows up as cheat history.
    json(fixture.run(&["launch", &fixture.game], "exit"));
    fixture.finish_game();
    assert_eq!(fixture.library().cheat_history(fixture.id()).unwrap().len(), 1);
}

#[test]
fn an_untrusted_or_broken_default_falls_back_to_a_normal_launch() {
    let fixture = Fixture::new();
    let tool = fixture.trainer(false);
    let message = failure(fixture.launch(&tool, "window"));
    is_blocked_with_normal_fallback(&message, "尚未在本机确认");
    assert_eq!(fixture.started_tools(), 0);
    assert_eq!(fixture.sessions(), serde_json::json!([]));
    assert!(fixture.library().cheat_history(fixture.id()).unwrap().is_empty());

    // The same game still launches normally with the original save check.
    json(fixture.run(&["launch", &fixture.game], "exit"));
    fixture.finish_game();
    assert_eq!(fixture.sessions().as_array().unwrap().len(), 1);
}

#[test]
fn a_tool_opened_while_running_is_shown_without_a_restore_point() {
    let fixture = Fixture::new();
    let tool = fixture.trainer(true);
    json(fixture.run(&["launch", &fixture.game], "exit"));
    let status = json(fixture.run(&["open-tool", &fixture.game, &tool.0, &tool.1], "window"));
    assert!(status["message"].as_str().unwrap().contains("没有使用前恢复点"));
    fixture.finish_game();
    let history = fixture.library().cheat_history(fixture.id()).unwrap();
    assert_eq!(history.len(), 1);
    assert!(history[0].restore_point.is_none());
    assert!(history[0].runs[0].while_running);
}

#[test]
fn a_manual_trainer_launch_still_shows_its_restore_point_in_history() {
    let fixture = Fixture::new();
    let tool = fixture.trainer(true);
    fixture.library().set_trainer_timing(&tool.0, Timing::Manual).unwrap();
    let receipt = json(fixture.launch(&tool, "window"));
    assert_eq!(receipt["tools"][0]["state"], "manual");
    let history = fixture.library().cheat_history(fixture.id()).unwrap();
    assert_eq!(history.len(), 1, "the cheat launch is in history while the game runs");
    assert!(history[0].running, "a checkpointed session is still running");
    assert!(history[0].restore_point.is_some());
    assert!(history[0].runs.is_empty(), "nothing was opened, so nothing claims it was");
    fixture.finish_game();
    assert!(!fixture.library().cheat_history(fixture.id()).unwrap()[0].running);
}

#[test]
fn deleting_a_used_trainer_for_good_keeps_its_history_and_the_version_it_names() {
    let fixture = Fixture::new();
    let tool = fixture.trainer(true);
    json(fixture.run(&["launch", &fixture.game], "exit"));
    json(fixture.run(&["open-tool", &fixture.game, &tool.0, &tool.1], "window"));
    fixture.finish_game();

    let mut library = fixture.library();
    library.delete_cheat(&tool.0).unwrap();
    library.purge_cheat(&tool.0).unwrap();
    assert!(library.cheat_trash().unwrap().is_empty());
    assert!(library.cheat_resources().unwrap().iter().all(|r| r.id != tool.0));
    let history = library.cheat_history(fixture.id()).unwrap();
    assert_eq!(history[0].runs[0].version_id, tool.1);
    assert_eq!(history[0].runs[0].name, "Trainer 源");
    // The version that history names is still readable here.
    assert_eq!(library.cheat_availability(&tool.1).unwrap(), game_launcher::Availability::Complete);
    assert!(library.inspect_originals(&tool.0, &tool.1).unwrap());
}
