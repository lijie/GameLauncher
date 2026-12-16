#![cfg(windows)]
//! Acceptance of launcher-run Agents: the fake Agent's seven behaviours driven through both
//! entries, the CLI (`cheats run`, behaviour picked by `FAKE_AGENT_MODE`) and the desktop session
//! (behaviour picked by `--mode` in the saved command template, as the player would write it).
//!
//! Every ending is checked for its status, exit code, run directory contents and summary text,
//! against a library that already holds a resource, a version, local trust, a default and a game
//! association, none of which may change until the player clicks import.
use game_launcher::catalog::Scope;
use game_launcher::{Installation, Library, agent, agent_run};
use serde_json::{Value, json};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant, SystemTime};
use tempfile::TempDir;

const CLI: &str = env!("CARGO_BIN_EXE_game-launcher");
const FAKE_AGENT: &str = env!("CARGO_BIN_EXE_game-launcher-fake-agent");

/// The desktop session is one per process and `tasklist` sees every test's Agents, so the tests
/// here take turns.
fn serial() -> MutexGuard<'static, ()> {
    static LOCK: Mutex<()> = Mutex::new(());
    LOCK.lock().unwrap_or_else(PoisonError::into_inner)
}

// ---------------------------------------------------------------------------------------------
// The library before the run: one game with a resource, a version, trust, a default and its
// association, so "nothing changed" is a claim about real rows.

struct Seeded {
    data: TempDir,
    game: i64,
}

fn seeded() -> Seeded {
    let data = TempDir::new().unwrap();
    let exe = data.path().join("Game.exe");
    std::fs::write(&exe, b"game").unwrap();
    let mut library = Library::open(data.path()).unwrap();
    let game = library
        .add(
            "Example Game".into(),
            Installation {
                executable: exe,
                args: Vec::new(),
                working_directory: None,
                save_directory: None,
            },
            None,
        )
        .unwrap()
        .id;
    let packages = TempDir::new().unwrap();
    let package = packages.path().join("seed");
    std::fs::create_dir_all(&package).unwrap();
    std::fs::write(
        package.join("manifest.json"),
        json!({
            "schemaVersion": 1,
            "gameId": game,
            "game": {"name": "Example Game"},
            "name": "Seeded Link",
            "type": "link",
            "files": [],
            "sourceUrl": "https://example.com/seeded-table",
        })
        .to_string(),
    )
    .unwrap();
    let report = agent::import(&mut library, &[package], true).unwrap();
    assert!(report.errors.is_empty(), "{:?}", report.errors);
    let version = report.items[0]["versionId"].as_str().unwrap().to_owned();
    library
        .set_cheat_default(game, Scope::Shared, Some(&version))
        .unwrap();
    drop(library);
    let db = rusqlite::Connection::open(data.path().join("library.sqlite3")).unwrap();
    db.execute(
        "INSERT INTO local_cheat_trust(fingerprint) VALUES ('seeded-fingerprint')",
        [],
    )
    .unwrap();
    drop(db);
    let seeded = Seeded { data, game };
    for (what, rows) in snapshot(seeded.path()) {
        assert!(!rows.is_empty(), "the seed must give {what} something to keep");
    }
    seeded
}

impl Seeded {
    fn path(&self) -> &Path {
        self.data.path()
    }
}

/// Every row that says what the player has, one list per thing an import, trust, default or
/// association would change.
fn snapshot(data: &Path) -> Vec<(&'static str, Vec<String>)> {
    let db = rusqlite::Connection::open_with_flags(
        data.join("library.sqlite3"),
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
    )
    .unwrap();
    let rows = |sql: &str| -> Vec<String> {
        let mut query = db.prepare(sql).unwrap();
        let columns = query.column_count();
        query
            .query_map([], |row| {
                Ok((0..columns)
                    .map(|i| format!("{:?}", row.get_ref(i).unwrap()))
                    .collect::<Vec<_>>()
                    .join("|"))
            })
            .unwrap()
            .map(Result::unwrap)
            .collect()
    };
    vec![
        ("资源", rows("SELECT id, metadata, deleted FROM cheat_resources ORDER BY id")),
        ("版本", rows("SELECT id, resource_id, data FROM cheat_versions ORDER BY id")),
        ("信任", rows("SELECT fingerprint FROM local_cheat_trust ORDER BY fingerprint")),
        ("默认", rows("SELECT entry_id, local, version_id FROM cheat_defaults ORDER BY 1, 2")),
        ("关联", rows("SELECT id, entry_id FROM cheat_resources ORDER BY id")),
    ]
}

fn assert_unchanged(data: &Path, before: &[(&'static str, Vec<String>)], when: &str) {
    for ((what, was), (_, now)) in before.iter().zip(snapshot(data)) {
        assert_eq!(was, &now, "{when}: {what} changed before the player clicked import");
    }
}

// ---------------------------------------------------------------------------------------------
// What a run leaves behind.

/// The run directory's contents as relative paths, without the fake Agent's own `pid-` markers.
fn contents(dir: &Path) -> Vec<String> {
    fn walk(root: &Path, dir: &Path, out: &mut Vec<String>) {
        for entry in std::fs::read_dir(dir).unwrap().flatten() {
            let path = entry.path();
            if path.is_dir() {
                walk(root, &path, out);
            } else {
                let name = path.strip_prefix(root).unwrap().to_string_lossy().replace('\\', "/");
                if !name.starts_with("pid-") {
                    out.push(name);
                }
            }
        }
    }
    let mut out = Vec::new();
    walk(dir, dir, &mut out);
    out.sort();
    out
}

fn agent_pids(dir: &Path) -> Vec<u32> {
    std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| entry.file_name().to_str()?.strip_prefix("pid-")?.parse().ok())
        .collect()
}

/// Which of `pids` are still a running fake Agent. Matching the image name too keeps a PID that
/// Windows has since handed to another process from reading as a leak.
fn running(pids: &[u32]) -> Vec<u32> {
    pids.iter()
        .copied()
        .filter(|pid| {
            let out = Command::new("tasklist")
                .args(["/FO", "CSV", "/NH", "/FI"])
                .arg(format!("PID eq {pid}"))
                .args(["/FI", "IMAGENAME eq game-launcher-fake-agent.exe"])
                .output()
                .unwrap();
            String::from_utf8_lossy(&out.stdout).contains(&format!("\"{pid}\""))
        })
        .collect()
}

fn until<T>(what: &str, mut ready: impl FnMut() -> Option<T>) -> T {
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        if let Some(value) = ready() {
            return value;
        }
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        thread::sleep(Duration::from_millis(50));
    }
}

/// The only run directory under `agent-runs` whose Agent has written `count` pid markers.
fn started_run(data: &Path, count: usize) -> PathBuf {
    until("the Agent's tree to start", || {
        std::fs::read_dir(data.join("agent-runs"))
            .ok()?
            .flatten()
            .map(|entry| entry.path())
            .find(|dir| agent_pids(dir).len() >= count)
    })
}

/// Checks the tree is gone, the run is left for diagnosis, and an Agent that tried to leave the
/// job was kept in it.
fn assert_ended_and_diagnosable(dir: &Path, mode: &str, note: &str) {
    let pids = agent_pids(dir);
    assert!(!pids.is_empty(), "{mode}: the Agent never started");
    assert_eq!(running(&pids), Vec::<u32>::new(), "{mode}: processes left behind");
    assert!(!dir.join("escaped").exists(), "{mode}: a child left the Job Object");
    assert_eq!(contents(dir), ["agent.log", "prompt.md"], "{mode}");
    let log = std::fs::read_to_string(dir.join("agent.log")).unwrap();
    assert!(log.contains(&format!("fake agent: {mode}")), "{mode}: {log}");
    assert!(log.contains(note), "{mode}: {log}");
    if mode == "ignore-cancel" {
        assert!(log.contains("breakaway refused"), "the escape was tried and refused: {log}");
    }
    let prompt = std::fs::read_to_string(dir.join("prompt.md")).unwrap();
    assert!(prompt.contains("## 代跑模式"), "{mode}: {prompt}");
}

// ---------------------------------------------------------------------------------------------
// The CLI entry.

struct Cli {
    code: i32,
    body: Value,
    stdout: String,
}

fn cli(data: &Path, mode: &str, extra: &[&str], json: bool) -> Cli {
    let command = format!("\"{FAKE_AGENT}\" -");
    let game = game_id(data);
    let mut args = vec!["cheats", "run", "--game", &game, "--command", &command];
    args.extend_from_slice(extra);
    if json {
        args.push("--json");
    }
    let output = Command::new(CLI)
        .env("GAME_LAUNCHER_DATA_DIR", data)
        .env("FAKE_AGENT_MODE", mode)
        .args(&args)
        .output()
        .unwrap();
    let stdout = String::from_utf8(output.stdout).unwrap();
    let body = if json {
        serde_json::from_str(stdout.trim()).unwrap_or_else(|e| panic!("{mode}: {e}: {stdout}"))
    } else {
        Value::Null
    };
    Cli {
        code: output.status.code().unwrap(),
        body,
        stdout,
    }
}

fn game_id(data: &Path) -> String {
    Library::open(data).unwrap().games().unwrap()[0].id.to_string()
}

/// One ending as both entries must report it.
struct Ending {
    mode: &'static str,
    /// `items[0].status` from the CLI.
    status: &'static str,
    /// The desktop summary's status, which calls a package validation refused `rejected`.
    desktop: &'static str,
    exit_code: Option<i32>,
    /// The first entry in the CLI's `errors`, which makes its exit code 1.
    error: Option<&'static str>,
    contents: &'static [&'static str],
    /// Words the desktop summary's sentence must hold.
    hint: &'static str,
}

const QUICK: &[Ending] = &[
    Ending {
        mode: "valid",
        status: "succeeded",
        desktop: "succeeded",
        exit_code: Some(0),
        error: None,
        contents: &["agent.log", "manifest.json", "prompt.md"],
        hint: "校验通过",
    },
    Ending {
        mode: "invalid",
        status: "succeeded",
        desktop: "rejected",
        exit_code: Some(0),
        error: Some("invalid_manifest"),
        contents: &["agent.log", "manifest.json", "prompt.md"],
        hint: "没有通过校验",
    },
    Ending {
        mode: "many",
        status: "ambiguous_manifest",
        desktop: "ambiguous_manifest",
        exit_code: Some(0),
        error: Some("ambiguous_manifest"),
        contents: &["a/manifest.json", "agent.log", "b/manifest.json", "prompt.md"],
        hint: "不止一个",
    },
    Ending {
        mode: "none",
        status: "no_manifest",
        desktop: "no_manifest",
        exit_code: Some(0),
        error: Some("no_manifest"),
        contents: &["agent.log", "prompt.md"],
        hint: "没有找到资源包",
    },
    Ending {
        mode: "exit",
        status: "failed",
        desktop: "failed",
        exit_code: Some(3),
        error: Some("agent_failed"),
        contents: &["agent.log", "prompt.md"],
        hint: "非零",
    },
];

#[test]
fn every_quick_ending_through_the_cli_reports_itself_and_leaves_the_library_alone() {
    let _serial = serial();
    let library = seeded();
    let before = snapshot(library.path());
    for ending in QUICK {
        let mode = ending.mode;
        let answer = cli(library.path(), mode, &[], true);
        let item = &answer.body["items"][0];
        assert_eq!(item["status"], ending.status, "{mode}: {}", answer.body);
        assert_eq!(item["exitCode"], json!(ending.exit_code), "{mode}");
        assert_eq!(item["game"]["id"].as_i64(), Some(library.game), "{mode}");
        let first_error = answer.body["errors"][0]["code"].as_str();
        assert_eq!(first_error, ending.error, "{mode}: {}", answer.body);
        assert_eq!(answer.code, i32::from(ending.error.is_some()), "{mode}");
        let run_dir = PathBuf::from(item["runDir"].as_str().unwrap());
        assert_eq!(contents(&run_dir), ending.contents, "{mode}");
        let has_package = ending.contents.contains(&"manifest.json");
        assert_eq!(item["manifestPath"].is_string(), has_package, "{mode}: {item}");
        assert_eq!(item["validation"].is_object(), has_package, "{mode}: {item}");
        assert!(run_dir.starts_with(library.path().join("agent-runs")), "{mode}");
        let log = std::fs::read_to_string(item["logPath"].as_str().unwrap()).unwrap();
        assert!(log.contains(&format!("fake agent: {mode}")), "{mode}: {log}");
        assert_eq!(running(&agent_pids(&run_dir)), Vec::<u32>::new(), "{mode}");
        assert_unchanged(library.path(), &before, mode);

        // The plain form says the same in one line, then the log's tail.
        let plain = cli(library.path(), mode, &[], false);
        assert_eq!(plain.code, answer.code, "{mode}");
        let line = plain.stdout.lines().next().unwrap_or_default();
        assert!(line.starts_with(ending.status), "{mode}: {line}");
        let code = ending.exit_code.unwrap();
        assert!(line.contains(&format!("返回码 {code}")), "{mode}: {line}");
        assert!(line.contains("日志 "), "{mode}: {line}");
        assert!(plain.stdout.contains(&format!("fake agent: {mode}")), "{mode}: {}", plain.stdout);
        assert_unchanged(library.path(), &before, mode);
    }
}

#[test]
fn an_agent_past_its_timeout_through_the_cli_is_ended_whole_and_reported() {
    let _serial = serial();
    let library = seeded();
    let before = snapshot(library.path());
    let started = Instant::now();
    let answer = cli(library.path(), "sleep", &["--timeout", "0.02"], true);
    assert!(started.elapsed() < Duration::from_secs(15), "{:?}", started.elapsed());
    let item = &answer.body["items"][0];
    assert_eq!(answer.code, 1, "{}", answer.body);
    assert_eq!(item["status"], "timeout");
    assert_eq!(item["exitCode"], agent_run::TIMEOUT_EXIT_CODE);
    assert_eq!(answer.body["errors"][0]["code"], "timeout");
    assert!(item["durationMs"].as_u64().unwrap() >= 1200, "{item}");
    let run_dir = PathBuf::from(item["runDir"].as_str().unwrap());
    assert_ended_and_diagnosable(&run_dir, "sleep", "运行超时");
    assert_unchanged(library.path(), &before, "timeout");

    let plain = cli(library.path(), "sleep", &["--timeout", "0.02"], false);
    let line = plain.stdout.lines().next().unwrap_or_default();
    assert!(line.starts_with("timeout"), "{line}");
    assert!(plain.stdout.contains("运行超时"), "{}", plain.stdout);
}

#[test]
fn an_agent_that_ignores_ctrl_c_is_still_ended_whole_when_the_cli_is_cancelled() {
    use windows_sys::Win32::System::Console::{CTRL_BREAK_EVENT, GenerateConsoleCtrlEvent};
    use windows_sys::Win32::System::Threading::CREATE_NEW_PROCESS_GROUP;

    let _serial = serial();
    let library = seeded();
    let before = snapshot(library.path());
    let command = format!("\"{FAKE_AGENT}\" -");
    let child = Command::new(CLI)
        .env("GAME_LAUNCHER_DATA_DIR", library.path())
        .env("FAKE_AGENT_MODE", "ignore-cancel")
        .args(["cheats", "run", "--game", &library.game.to_string(), "--command", &command, "--json"])
        .creation_flags(CREATE_NEW_PROCESS_GROUP)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let run_dir = started_run(library.path(), 2);
    // SAFETY: the group exists for as long as the child is running.
    unsafe { GenerateConsoleCtrlEvent(CTRL_BREAK_EVENT, child.id()) };
    let output = child.wait_with_output().unwrap();
    let stdout = String::from_utf8(output.stdout).unwrap();
    let body: Value = serde_json::from_str(stdout.trim()).unwrap_or_else(|e| panic!("{e}: {stdout}"));
    assert_eq!(output.status.code(), Some(1), "{body}");
    let item = &body["items"][0];
    assert_eq!(item["status"], "cancelled", "{body}");
    assert_eq!(item["exitCode"], agent_run::CANCELLED_EXIT_CODE);
    assert_eq!(body["errors"][0]["code"], "cancelled");
    assert_eq!(PathBuf::from(item["runDir"].as_str().unwrap()), run_dir);
    assert_ended_and_diagnosable(&run_dir, "ignore-cancel", "已取消");
    assert_unchanged(library.path(), &before, "cancel");
}

// ---------------------------------------------------------------------------------------------
// The desktop entry: the same session the cheats page drives.

fn desktop(library: &Seeded, mode: &str, limit: Duration) -> agent::session::View {
    agent_run::save_command(
        library.path(),
        &format!("\"{FAKE_AGENT}\" --file {{prompt}} --mode {mode}"),
    )
    .unwrap();
    let prepared = agent::session::prepare_within(library.path(), library.game, limit);
    assert_eq!(prepared.phase, agent::session::Phase::Prepared, "{mode}: {prepared:?}");
    let started = agent::session::start();
    assert_eq!(started.phase, agent::session::Phase::Running, "{mode}");
    assert_eq!(started.command, prepared.command, "{mode}: the preview is what runs");
    started
}

fn finished(mode: &str) -> agent::session::View {
    until(&format!("{mode} to finish"), || {
        let view = agent::session::view();
        (view.phase == agent::session::Phase::Finished).then_some(view)
    })
}

/// What every desktop summary must hold, whatever the ending.
fn assert_summary(view: &agent::session::View, mode: &str, status: &str, hint: &str) {
    assert_eq!(view.status, Some(status), "{mode}: {view:?}");
    assert!(view.hint.contains(hint), "{mode}: {}", view.hint);
    assert!(view.duration_ms.is_some(), "{mode}");
    assert!(!view.log_tail.is_empty(), "{mode}: an empty tail is a blank panel");
    let log = view.log_path.as_ref().expect("a log path");
    assert!(log.is_file(), "{mode}");
    assert!(view.log_tail.iter().any(|line| line.contains("[启动器]")), "{mode}: {:?}", view.log_tail);
}

#[test]
fn every_ending_through_the_desktop_session_reports_itself_and_leaves_the_library_alone() {
    let _serial = serial();
    let library = seeded();
    let before = snapshot(library.path());
    let limit = Duration::from_secs(60);

    for ending in QUICK {
        let mode = ending.mode;
        desktop(&library, mode, limit);
        let view = finished(mode);
        assert_summary(&view, mode, ending.desktop, ending.hint);
        assert_eq!(view.exit_code, ending.exit_code, "{mode}");
        let run_dir = view.run_dir.clone().unwrap();
        assert_eq!(contents(&run_dir), ending.contents, "{mode}");
        assert_eq!(view.can_import, mode == "valid", "{mode}: only a passing package comes in");
        assert_eq!(view.manifest_path.is_some(), ending.contents.contains(&"manifest.json"), "{mode}");
        assert_eq!(running(&agent_pids(&run_dir)), Vec::<u32>::new(), "{mode}");
        assert_unchanged(library.path(), &before, mode);
        agent::session::discard();
    }

    // Timeout: the run ends whole at its limit and the summary says so.
    desktop(&library, "sleep", Duration::from_secs(2));
    let view = finished("sleep");
    assert_summary(&view, "sleep", "timeout", "运行超时");
    assert_eq!(view.exit_code, Some(agent_run::TIMEOUT_EXIT_CODE));
    assert!(!view.can_import);
    assert_ended_and_diagnosable(view.run_dir.as_ref().unwrap(), "sleep", "运行超时");
    assert_unchanged(library.path(), &before, "timeout");
    agent::session::discard();

    // Cancel: an Agent that ignores Ctrl+C and tries to leave the job is ended all the same.
    let started = desktop(&library, "ignore-cancel", limit);
    let run_dir = started.run_dir.clone().unwrap();
    until("the Agent's tree to start", || (agent_pids(&run_dir).len() >= 2).then_some(()));
    let asked = Instant::now();
    agent::session::cancel();
    let view = finished("ignore-cancel");
    assert!(asked.elapsed() < Duration::from_secs(5), "{:?}", asked.elapsed());
    assert_summary(&view, "ignore-cancel", "cancelled", "已取消");
    assert_eq!(view.exit_code, Some(agent_run::CANCELLED_EXIT_CODE));
    assert_ended_and_diagnosable(&run_dir, "ignore-cancel", "已取消");
    assert_unchanged(library.path(), &before, "cancel");
    // The page can run again straight away.
    agent::session::discard();
    assert_eq!(agent::session::view().phase, agent::session::Phase::Idle);

    // Only the player's click imports. The package the run validated is what comes in, and
    // trust and the default stay exactly as they were: importing grants neither.
    desktop(&library, "valid", limit);
    let view = finished("valid");
    assert!(view.can_import);
    // The import panel has the player confirm which game the package is for, then imports it.
    let mut opened = Library::open(library.path()).unwrap();
    let manifest = view.manifest_path.clone().unwrap();
    let mut package = game_launcher::packages::validate_package(&manifest, None).unwrap();
    package.retarget(Some(library.game), None);
    let imported = opened.import_cheat(&package).unwrap();
    assert!(imported.created_resource);
    drop(opened);
    let after = snapshot(library.path());
    assert_ne!(after[0], before[0], "the click adds the resource");
    assert_ne!(after[1], before[1], "and its version");
    assert_eq!(after[2], before[2], "importing does not trust");
    assert_eq!(after[3], before[3], "importing does not set a default");
    agent::session::discard();
}

// ---------------------------------------------------------------------------------------------
// Retention and the stale lock, through the CLI.

/// Sets a directory's creation time, which is what retention reads.
fn set_created(dir: &Path, at: SystemTime) {
    use std::fs::FileTimes;
    use std::os::windows::fs::{FileTimesExt, OpenOptionsExt};
    const FILE_WRITE_ATTRIBUTES: u32 = 0x100;
    const FILE_FLAG_BACKUP_SEMANTICS: u32 = 0x0200_0000;
    let handle = std::fs::OpenOptions::new()
        .access_mode(FILE_WRITE_ATTRIBUTES)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS)
        .open(dir)
        .unwrap();
    handle.set_times(FileTimes::new().set_created(at)).unwrap();
}

#[test]
fn starting_a_run_removes_runs_past_the_newest_ten_or_older_than_seven_days() {
    let _serial = serial();
    let library = seeded();
    let runs = library.path().join("agent-runs");
    let hour = Duration::from_secs(60 * 60);
    let now = SystemTime::now();
    // Twelve recent runs, an hour apart, newest first.
    let recent: Vec<PathBuf> = (0..12)
        .map(|i| {
            let dir = runs.join(format!("20261216-{:06}-{}", 120000 - i * 100, library.game));
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(dir.join("agent.log"), "kept for diagnosis").unwrap();
            set_created(&dir, now - hour * (i as u32 + 1));
            dir
        })
        .collect();
    let week_old = runs.join(format!("20261208-120000-{}", library.game));
    std::fs::create_dir_all(&week_old).unwrap();
    set_created(&week_old, now - hour * 24 * 8);
    // Something that is not a run is never the launcher's to remove, however old.
    let other = runs.join("notes");
    std::fs::create_dir_all(&other).unwrap();
    set_created(&other, now - hour * 24 * 30);

    let answer = cli(library.path(), "none", &[], true);
    let current = PathBuf::from(answer.body["items"][0]["runDir"].as_str().unwrap());

    // The new run is the newest of ten; the nine before it stay untouched.
    for dir in &recent[..9] {
        assert_eq!(
            std::fs::read_to_string(dir.join("agent.log")).unwrap(),
            "kept for diagnosis",
            "{dir:?}"
        );
    }
    for dir in &recent[9..] {
        assert!(!dir.exists(), "beyond the newest ten: {dir:?}");
    }
    assert!(!week_old.exists(), "older than seven days");
    assert!(other.is_dir(), "not a run directory");
    assert!(current.join("agent.log").is_file());
    let left = std::fs::read_dir(&runs)
        .unwrap()
        .flatten()
        .filter(|entry| entry.path().is_dir() && entry.path() != other)
        .count();
    assert_eq!(left, 10);
}

#[test]
fn a_lock_left_by_a_killed_cli_is_taken_over_and_its_agent_did_not_survive_it() {
    let _serial = serial();
    let library = seeded();
    let command = format!("\"{FAKE_AGENT}\" -");
    let mut first = Command::new(CLI)
        .env("GAME_LAUNCHER_DATA_DIR", library.path())
        .env("FAKE_AGENT_MODE", "sleep")
        .args(["cheats", "run", "--game", &library.game.to_string(), "--command", &command, "--json"])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let run_dir = started_run(library.path(), 1);
    let active = library.path().join("agent-runs").join("active.json");
    assert!(active.is_file());
    // A launcher killed outright: no handler runs, so its holder record is left behind.
    first.kill().unwrap();
    first.wait().unwrap();
    assert!(active.is_file(), "a killed launcher leaves its holder record");
    let pids = agent_pids(&run_dir);
    until("the orphaned Agent to end with its job", || running(&pids).is_empty().then_some(()));
    // Its run directory and log stay for diagnosis.
    assert!(run_dir.join("agent.log").is_file());
    assert!(run_dir.join("prompt.md").is_file());

    let answer = cli(library.path(), "valid", &[], true);
    assert_eq!(answer.code, 0, "{}", answer.body);
    assert_eq!(answer.body["items"][0]["status"], "succeeded");
    assert!(!active.exists(), "the taken-over lock is released when the run ends");
}
