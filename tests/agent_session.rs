#![cfg(windows)]
//! The cheats page's run, driven exactly as the desktop drives it: prepare shows the command line,
//! start runs it in the background, the view follows the log, and the summary ends it.
//!
//! The session is one run per launcher, so this binary holds a single test and keeps every step in
//! order.
use game_launcher::{Library, Installation, agent, agent_run};
use serde_json::json;
use std::path::Path;
use std::thread;
use std::time::{Duration, Instant};

const FAKE_AGENT: &str = env!("CARGO_BIN_EXE_game-launcher-fake-agent");

fn add_game(data: &Path) -> i64 {
    let mut library = Library::open(data).unwrap();
    let exe = data.join("Game.exe");
    std::fs::write(&exe, []).unwrap();
    library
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
        .id
}

fn link(name: &str) -> String {
    json!({
        "schemaVersion": 1,
        "game": {"name": "Example Game"},
        "name": name,
        "type": "link",
        "files": [],
        "sourceUrl": "https://example.com/table",
    })
    .to_string()
}

/// Waits until the run ends, then returns the summary. Polls like the page does.
fn wait(finished: impl Fn(&agent::session::View) -> bool) -> agent::session::View {
    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        let view = agent::session::view();
        if finished(&view) {
            return view;
        }
        assert!(Instant::now() < deadline, "run did not end: {view:?}");
        thread::sleep(Duration::from_millis(50));
    }
}

#[test]
fn prepare_run_and_summarise_one_game_the_way_the_cheats_page_does() {
    let data = tempfile::tempdir().unwrap();
    let game = add_game(data.path());
    let package = data.path().join("package.json");
    std::fs::write(&package, link("Example Link")).unwrap();

    // 1. Preparing writes the prompt and shows exactly the command that will run. Nothing starts.
    agent_run::save_command(
        data.path(),
        &format!("\"{FAKE_AGENT}\" --file {{prompt}} --manifest \"{}\"", package.display()),
    )
    .unwrap();
    let prepared = agent::session::prepare(data.path(), game);
    assert_eq!(prepared.phase, agent::session::Phase::Prepared);
    assert_eq!(prepared.game, Some(game));
    assert!(prepared.command.contains("--file"), "{}", prepared.command);
    let prompt = prepared.prompt_path.clone().expect("a prompt path");
    assert!(prompt.is_file(), "the prompt is written before starting");
    assert!(prepared.log_path.is_some());
    assert!(!prepared.can_import, "nothing to import before a run");

    // 2. Starting runs it; the view follows the Agent and reports the same command.
    let started = agent::session::start();
    assert_eq!(started.phase, agent::session::Phase::Running);
    assert_eq!(started.command, prepared.command, "the preview is what runs");
    let running = agent::session::view();
    assert_eq!(running.phase, agent::session::Phase::Running);

    // 3. The summary keeps the return code, the time, the log tail, the log path and the check.
    let done = wait(|view| view.phase == agent::session::Phase::Finished);
    assert_eq!(done.status, Some("succeeded"), "{done:?}");
    assert_eq!(done.exit_code, Some(0));
    assert!(done.duration_ms.is_some());
    assert!(!done.log_tail.is_empty(), "the tail is kept for the summary");
    let log = done.log_path.clone().expect("a log path");
    assert!(log.is_file());
    assert_eq!(done.log_tail, agent::log_tail(&log, agent::session::TAIL));
    assert_eq!(done.manifest_path, Some(done.run_dir.clone().unwrap().join("manifest.json")));
    let validation = done.validation.as_ref().expect("the package was checked");
    assert_eq!(validation["errors"], json!([]), "{validation:?}");
    assert!(done.can_import, "a passing package may come into the import preview");
    assert!(!done.hint.trim().is_empty());

    // 4. Importing is still the player's click: preparing and running changed no resource.
    let library = Library::open(data.path()).unwrap();
    assert!(library.cheat_resources().unwrap().is_empty());

    // 5. A new preparation replaces the summary, and discarding it cleans up its directory.
    let next = agent::session::prepare(data.path(), game);
    assert_eq!(next.phase, agent::session::Phase::Prepared);
    let dir = next.run_dir.clone().unwrap();
    agent::session::cancel();
    // A preparation given up never starts, and its directory goes with it.
    let ended = agent::session::view();
    assert_eq!(ended.phase, agent::session::Phase::Finished);
    assert_eq!(ended.status, Some("cancelled"));
    assert!(!dir.exists(), "a cancelled preparation leaves no directory");
    agent::session::discard();
    assert_eq!(agent::session::view().phase, agent::session::Phase::Idle);

    // 6. An Agent that leaves no package gets a readable summary, not a blank panel.
    agent_run::save_command(data.path(), &format!("\"{FAKE_AGENT}\" --file {{prompt}}")).unwrap();
    agent::session::prepare(data.path(), game);
    agent::session::start();
    let missing = wait(|view| view.phase == agent::session::Phase::Finished);
    assert_eq!(missing.status, Some("no_manifest"), "{missing:?}");
    assert!(missing.manifest_path.is_none());
    assert!(!missing.can_import, "nothing to import without a package");
    assert!(missing.hint.contains("没有找到资源包"), "{}", missing.hint);
    assert!(missing.log_path.is_some_and(|log| log.is_file()));

    // 7. Two packages it could not decide between is its own ending, with both named.
    agent_run::save_command(
        data.path(),
        &format!("\"{FAKE_AGENT}\" --file {{prompt}} --mode two-manifests --manifest \"{}\"", package.display()),
    )
    .unwrap();
    agent::session::prepare(data.path(), game);
    agent::session::start();
    let ambiguous = wait(|view| view.phase == agent::session::Phase::Finished);
    assert_eq!(ambiguous.status, Some("ambiguous_manifest"), "{ambiguous:?}");
    assert!(!ambiguous.can_import);
    assert!(!ambiguous.hint.trim().is_empty());

    // 8. A package that validate rejects is not reported as passing, and cannot be brought in.
    let mut bad: serde_json::Value = serde_json::from_str(&link("Bad")).unwrap();
    bad["trusted"] = json!(true);
    let rejected_package = data.path().join("rejected.json");
    std::fs::write(&rejected_package, bad.to_string()).unwrap();
    agent_run::save_command(
        data.path(),
        &format!("\"{FAKE_AGENT}\" --file {{prompt}} --manifest \"{}\"", rejected_package.display()),
    )
    .unwrap();
    agent::session::prepare(data.path(), game);
    agent::session::start();
    let rejected = wait(|view| view.phase == agent::session::Phase::Finished);
    assert_eq!(rejected.status, Some("rejected"), "{rejected:?}");
    assert!(!rejected.can_import, "a rejected package cannot be imported");
    let errors = rejected.validation.as_ref().and_then(|v| v["errors"].as_array());
    assert!(errors.is_some_and(|errors| !errors.is_empty()), "{rejected:?}");
    assert!(!rejected.hint.contains("校验通过"), "{}", rejected.hint);

    // 9. A nonzero exit is a failure that still names where the log is.
    agent_run::save_command(
        data.path(),
        &format!("\"{FAKE_AGENT}\" --file {{prompt}} --exit 3"),
    )
    .unwrap();
    agent::session::prepare(data.path(), game);
    agent::session::start();
    let failed = wait(|view| view.phase == agent::session::Phase::Finished);
    assert_eq!(failed.status, Some("failed"), "{failed:?}");
    assert_eq!(failed.exit_code, Some(3));
    assert!(!failed.can_import);
    assert!(!failed.hint.trim().is_empty());
    agent::session::discard();

    // 10. An Agent that does not exist is a failure with the command line kept, and no directory.
    agent_run::save_command(data.path(), r#""C:\does
ot\existgent.exe" --file {prompt}"#).unwrap();
    agent::session::prepare(data.path(), game);
    agent::session::start();
    let missing_agent = wait(|view| view.phase == agent::session::Phase::Finished);
    assert_eq!(missing_agent.status, Some("failed"), "{missing_agent:?}");
    assert!(missing_agent.error.is_some());
    assert!(!missing_agent.hint.trim().is_empty());
    assert!(missing_agent.command.contains("does"), "{}", missing_agent.command);
    agent::session::discard();
}
