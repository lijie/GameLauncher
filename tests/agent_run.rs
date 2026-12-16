//! The run lifecycle of launcher-run Agents, driven through the fake Agent.
use game_launcher::agent_run::{self, Ended, RunRequest, Status};
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::thread;
use std::time::{Duration, Instant};

const FAKE_AGENT: &str = env!("CARGO_BIN_EXE_game-launcher-fake-agent");

fn request<'a>(data: &'a Path, command: &'a str, mode: &str) -> RunRequest<'a> {
    RunRequest {
        data_dir: data,
        game: 12,
        command,
        prompt: "找金手指",
        timeout: Duration::from_secs(60),
        env: vec![(OsString::from("FAKE_AGENT_MODE"), OsString::from(mode))],
        headless: false,
        cancel: Default::default(),
    }
}

fn agent(args: &str) -> String {
    format!("\"{FAKE_AGENT}\" {args}")
}

fn run(request: RunRequest) -> (PathBuf, Ended) {
    let run = agent_run::start(request).unwrap();
    let dir = run.dir().to_owned();
    (dir, run.wait())
}

#[test]
fn a_successful_run_keeps_the_prompt_and_both_output_streams_in_its_directory() {
    let data = tempfile::tempdir().unwrap();
    let command = agent("--file {prompt}");
    let (dir, ended) = run(request(data.path(), &command, "echo"));

    assert_eq!(ended.status, Status::Succeeded);
    assert_eq!(ended.exit_code, Some(0));
    assert_eq!(dir.parent().unwrap(), data.path().join("agent-runs"));
    let name = dir.file_name().unwrap().to_str().unwrap();
    assert!(name.ends_with("-12"), "{name}");
    assert_eq!(
        fs::read_to_string(dir.join("prompt.md")).unwrap(),
        "找金手指"
    );
    let log = fs::read_to_string(dir.join("agent.log")).unwrap();
    assert!(log.contains("arg: --file"), "{log}");
    assert!(
        log.contains(&format!("arg: {}", dir.join("prompt.md").display())),
        "{log}"
    );
    assert!(log.contains("stderr: fake agent"), "{log}");
}

#[test]
fn a_template_without_a_placeholder_feeds_the_prompt_on_stdin() {
    let data = tempfile::tempdir().unwrap();
    let command = agent("exec -");
    let (dir, ended) = run(request(data.path(), &command, "echo"));
    assert_eq!(ended.status, Status::Succeeded);
    let log = fs::read_to_string(dir.join("agent.log")).unwrap();
    assert!(log.contains("stdin: 找金手指"), "{log}");
}

#[test]
fn a_nonzero_exit_is_a_failure_with_its_code() {
    let data = tempfile::tempdir().unwrap();
    let command = agent("-");
    let mut request = request(data.path(), &command, "echo");
    request.env.push(("FAKE_AGENT_EXIT".into(), "3".into()));
    let (dir, ended) = run(request);
    assert_eq!(ended.status, Status::Failed);
    assert_eq!(ended.exit_code, Some(3));
    let log = fs::read_to_string(dir.join("agent.log")).unwrap();
    assert!(log.contains("返回码 3"), "{log}");
}

#[test]
fn a_missing_agent_fails_after_leaving_its_run_directory_and_log() {
    let data = tempfile::tempdir().unwrap();
    let missing = data.path().join("no-such-agent.exe");
    let command = format!("\"{}\" -", missing.display());
    let (dir, ended) = run(request(data.path(), &command, "echo"));
    assert_eq!(ended.status, Status::Failed);
    assert_eq!(ended.exit_code, None);
    let error = ended.error.unwrap();
    assert!(error.contains("无法启动 Agent"), "{error}");
    assert_eq!(
        fs::read_to_string(dir.join("prompt.md")).unwrap(),
        "找金手指"
    );
    let log = fs::read_to_string(dir.join("agent.log")).unwrap();
    assert!(log.contains("无法启动 Agent"), "{log}");
}

/// The PIDs the fake Agent's processes wrote into the run directory.
fn agent_pids(dir: &Path) -> Vec<u32> {
    fs::read_dir(dir)
        .unwrap()
        .flatten()
        .filter_map(|entry| {
            entry
                .file_name()
                .to_str()?
                .strip_prefix("pid-")?
                .parse()
                .ok()
        })
        .collect()
}

fn wait_for_pids(dir: &Path, count: usize) -> Vec<u32> {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let pids = agent_pids(dir);
        if pids.len() >= count {
            return pids;
        }
        assert!(Instant::now() < deadline, "only {pids:?} started");
        thread::sleep(Duration::from_millis(20));
    }
}

/// Asks `tasklist` whether any of `pids` is still running.
fn running(pids: &[u32]) -> Vec<u32> {
    let out = Command::new("tasklist")
        .args(["/FO", "CSV", "/NH"])
        .output()
        .unwrap();
    let out = String::from_utf8_lossy(&out.stdout);
    pids.iter()
        .copied()
        .filter(|pid| out.contains(&format!("\"{pid}\"")))
        .collect()
}

#[test]
fn a_run_past_its_timeout_ends_the_whole_tree_and_reports_timeout() {
    let data = tempfile::tempdir().unwrap();
    let command = agent("-");
    let mut request = request(data.path(), &command, "tree");
    request.timeout = Duration::from_secs(2);
    let started = Instant::now();
    let (dir, ended) = run(request);
    let took = started.elapsed();

    assert_eq!(ended.status, Status::Timeout);
    assert_eq!(ended.exit_code, Some(agent_run::TIMEOUT_EXIT_CODE));
    assert!(
        took >= Duration::from_secs(2) && took < Duration::from_secs(6),
        "{took:?}"
    );
    let pids = agent_pids(&dir);
    assert_eq!(pids.len(), 2, "the Agent and the process it started");
    assert_eq!(running(&pids), Vec::<u32>::new());
    let log = fs::read_to_string(dir.join("agent.log")).unwrap();
    assert!(log.contains("运行超时"), "{log}");
}

#[test]
fn cancelling_ends_the_whole_tree_promptly() {
    let data = tempfile::tempdir().unwrap();
    let command = agent("-");
    let run = agent_run::start(request(data.path(), &command, "tree")).unwrap();
    let dir = run.dir().to_owned();
    let pids = wait_for_pids(&dir, 2);
    let canceller = run.canceller();
    let started = Instant::now();
    canceller.cancel();
    let ended = run.wait();

    assert_eq!(ended.status, Status::Cancelled);
    assert_eq!(ended.exit_code, Some(agent_run::CANCELLED_EXIT_CODE));
    assert!(
        started.elapsed() < Duration::from_secs(3),
        "{:?}",
        started.elapsed()
    );
    assert_eq!(running(&pids), Vec::<u32>::new());
    let log = fs::read_to_string(dir.join("agent.log")).unwrap();
    assert!(log.contains("已取消"), "{log}");
}

#[test]
fn a_run_dropped_without_waiting_ends_its_tree() {
    let data = tempfile::tempdir().unwrap();
    let command = agent("-");
    let run = agent_run::start(request(data.path(), &command, "tree")).unwrap();
    let pids = wait_for_pids(run.dir(), 2);
    drop(run);
    let deadline = Instant::now() + Duration::from_secs(5);
    while !running(&pids).is_empty() {
        assert!(
            Instant::now() < deadline,
            "{:?} still running",
            running(&pids)
        );
        thread::sleep(Duration::from_millis(50));
    }
}

#[test]
fn a_second_run_is_refused_while_the_first_holds_the_lock() {
    let data = tempfile::tempdir().unwrap();
    let command = agent("-");
    let first = agent_run::start(request(data.path(), &command, "sleep")).unwrap();

    let refused = agent_run::start(request(data.path(), &command, "echo"))
        .err()
        .unwrap();
    let busy = refused.downcast_ref::<agent_run::Busy>().unwrap();
    assert_eq!(busy.pid, Some(std::process::id()));
    assert_eq!(busy.run_dir.as_deref(), Some(first.dir()));
    let message = refused.to_string();
    assert!(message.contains("另一个代跑正在进行"), "{message}");
    assert!(
        message.contains(&first.dir().display().to_string()),
        "{message}"
    );
    let runs = fs::read_dir(data.path().join("agent-runs"))
        .unwrap()
        .flatten();
    assert_eq!(
        runs.filter(|entry| entry.path().is_dir()).count(),
        1,
        "no directory for the refused run"
    );

    first.canceller().cancel();
    assert_eq!(first.wait().status, Status::Cancelled);
    let (_, ended) = run(request(data.path(), &command, "echo"));
    assert_eq!(
        ended.status,
        Status::Succeeded,
        "the lock is free once the first run ends"
    );
}

#[test]
fn a_lock_left_by_a_launcher_that_crashed_is_taken_over() {
    let data = tempfile::tempdir().unwrap();
    let runs = data.path().join("agent-runs");
    // What a launcher killed mid-run leaves: its lock file, its holder record and its directory.
    // The OS released its file lock when the process died.
    fs::create_dir_all(runs.join("20261216-120000-12")).unwrap();
    fs::write(runs.join("run.lock"), "").unwrap();
    fs::write(
        runs.join("active.json"),
        r#"{"pid":4294967290,"runDir":"C:\gone\20261216-120000-12"}"#,
    )
    .unwrap();

    let command = agent("-");
    let (_, ended) = run(request(data.path(), &command, "echo"));
    assert_eq!(ended.status, Status::Succeeded);
    assert!(!runs.join("active.json").exists(), "released with the lock");
}

#[test]
fn the_library_stays_free_for_other_commands_during_a_run() {
    let data = tempfile::tempdir().unwrap();
    drop(game_launcher::Library::open(data.path()).unwrap());
    let command = agent("-");
    let run = agent_run::start(request(data.path(), &command, "sleep")).unwrap();
    wait_for_pids(run.dir(), 1);

    let library = game_launcher::Library::open(data.path()).unwrap();
    assert!(library.games().unwrap().is_empty());
    drop(library);
    // A writer that refuses to wait gets the write lock, so the run holds no transaction.
    let writer = rusqlite::Connection::open(data.path().join("library.sqlite3")).unwrap();
    writer.busy_timeout(Duration::ZERO).unwrap();
    writer.execute_batch("BEGIN EXCLUSIVE; COMMIT;").unwrap();

    run.canceller().cancel();
    assert_eq!(run.wait().status, Status::Cancelled);
}

#[test]
fn what_the_command_line_previews_is_what_the_agent_actually_receives() {
    let data = tempfile::tempdir().unwrap();
    // The prompt goes by path; the preview is built the way the page builds it.
    let command = format!("\"{FAKE_AGENT}\" --file {{prompt}}");
    let prepared = agent_run::prepare(request(data.path(), &command, "echo")).unwrap();
    let line = prepared.invocation();
    let preview = game_launcher::agent::session::command_line(&line.program, &line.args);
    // The run directory, and therefore the prompt path, is decided before starting.
    let prompt = prepared.dir().join("prompt.md");
    // Only a word with a space is quoted, so the preview is the command line itself, not a form.
    assert_eq!(preview, format!("{FAKE_AGENT} --file {}", prompt.display()));
    assert!(!preview.contains('"'));
    let dir = prepared.dir().to_owned();

    let ended = agent_run::spawn_prepared(prepared).unwrap().wait();
    assert_eq!(ended.status, Status::Succeeded);
    let log = fs::read_to_string(dir.join("agent.log")).unwrap();
    // Every word of the preview arrived, in order, as one argument each.
    assert!(log.contains("arg: --file"), "{log}");
    assert!(
        log.contains(&format!("arg: {}", prompt.display())),
        "{log}"
    );
}

#[test]
fn preparing_alone_takes_no_run_lock_and_writes_nothing_but_the_directory() {
    let data = tempfile::tempdir().unwrap();
    let command = agent("-");
    let prepared = agent_run::prepare(request(data.path(), &command, "echo")).unwrap();
    // Nothing runs, so no lock file is held and no Agent process exists.
    assert!(agent_pids(prepared.dir()).is_empty());
    // Another preparation may be made while one waits: the lock is taken only on start.
    let second = agent_run::prepare(request(data.path(), &command, "echo")).unwrap();
    assert_ne!(prepared.dir(), second.dir());
    // The prompt is already on disk, so the page can show what the Agent will be told.
    let prompt = fs::read_to_string(prepared.dir().join("prompt.md")).unwrap();
    assert_eq!(prompt, "找金手指");
}
