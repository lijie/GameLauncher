//! A harmless stand-in for an Agent CLI, used only by tests.
//!
//! `--mode <mode>`, else `FAKE_AGENT_MODE`, picks the behaviour. The seven an Agent can show the
//! launcher:
//!
//! - `valid`: writes a package that `cheats validate` accepts to `manifest.json`, then exits 0.
//! - `invalid`: writes a package that claims `"trusted": true`, which validation refuses.
//! - `many`: writes a valid package to both `a/manifest.json` and `b/manifest.json`.
//! - `none`: finishes normally and leaves no package.
//! - `exit`: prints, then exits with `--exit`, else `FAKE_AGENT_EXIT`, else 3, leaving no package.
//! - `sleep`: waits ten minutes, long past any test timeout.
//! - `ignore-cancel`: ignores every console control event, starts a child that tries to leave the
//!   run's Job Object and does the same, then waits ten minutes. Only ending the job can stop it.
//!   (The launcher starts Agents without a console, so a cancel never reaches them as a signal;
//!   this mode proves the job is what ends them.)
//!
//! And the older helpers the lifecycle tests use:
//!
//! - `echo` (default): copies `--manifest <file>` to `manifest.json` if given, prints its
//!   arguments and stdin to stdout, a line to stderr, then exits with `--exit`, else
//!   `FAKE_AGENT_EXIT` (default 0).
//! - `two-manifests`: copies `--manifest` to `a/manifest.json` and `b/manifest.json`.
//! - `tree`: starts a `sleep` copy of itself and waits for it.
//!
//! Every copy first writes `pid-<pid>` into its working directory so tests can check that the
//! whole tree is gone, and every mode reads stdin and says what it did on stdout and stderr, so
//! the log has something in it.
use serde_json::json;
use std::io::{Read, Write};
use std::os::windows::process::CommandExt;
use std::time::Duration;
use std::{env, fs, io, process, thread};

const LONG: Duration = Duration::from_secs(600);

/// The smallest package validation accepts: a link to a cheat table.
fn package(trusted: bool) -> String {
    let mut package = json!({
        "schemaVersion": 1,
        "game": {"name": "Example Game"},
        "name": "Fake Agent Link",
        "type": "link",
        "files": [],
        "sourceUrl": "https://example.com/fake-agent-table",
    });
    if trusted {
        package["trusted"] = json!(true);
    }
    package.to_string()
}

fn write_in(folder: &str, text: &str) {
    let _ = fs::create_dir_all(folder);
    let _ = fs::write(format!("{folder}/manifest.json"), text);
}

/// Starts a copy of this program in `mode`. With `escape`, it first asks to leave the Job Object;
/// a job that forbids that makes the request fail, and the copy is started inside it instead.
fn spawn_self(mode: &str, escape: bool) -> process::Child {
    use windows_sys::Win32::System::Threading::{
        CREATE_BREAKAWAY_FROM_JOB, CREATE_NEW_PROCESS_GROUP,
    };
    let command = || {
        let mut command = process::Command::new(env::current_exe().unwrap());
        command.env("FAKE_AGENT_MODE", mode);
        command
    };
    if escape {
        match command()
            .creation_flags(CREATE_BREAKAWAY_FROM_JOB | CREATE_NEW_PROCESS_GROUP)
            .spawn()
        {
            // An escape is recorded for the test to fail on, then ended here, so a launcher that
            // allows breakaway does not leave a hidden process running after the test.
            Ok(mut escaped) => {
                let _ = fs::write("escaped", "");
                let _ = escaped.kill();
                let _ = escaped.wait();
            }
            Err(error) => println!("breakaway refused: {error}"),
        }
    }
    command().spawn().unwrap()
}

fn ignore_ctrl() {
    use windows_sys::Win32::System::Console::SetConsoleCtrlHandler;
    unsafe extern "system" fn handled(_event: u32) -> i32 {
        1
    }
    // SAFETY: The handler is a plain function that lives as long as the process.
    unsafe { SetConsoleCtrlHandler(Some(handled), 1) };
}

fn main() {
    let _ = fs::write(format!("pid-{}", process::id()), "");
    let args: Vec<String> = env::args().skip(1).collect();
    let flag = |name: &str| {
        args.windows(2)
            .find(|pair| pair[0] == name)
            .map(|pair| pair[1].clone())
    };
    let copied = flag("--manifest").map(|path| fs::read_to_string(path).unwrap_or_default());
    let mode = flag("--mode").or_else(|| env::var("FAKE_AGENT_MODE").ok());
    let mode = mode.as_deref().unwrap_or("echo");
    let mut stdin = String::new();
    // A prompt by path leaves stdin null; one fed on stdin is read so the launcher never blocks.
    let _ = io::stdin().read_to_string(&mut stdin);
    let mut out = io::stdout();
    writeln!(out, "fake agent: {mode}").unwrap();
    let _ = out.flush();
    match mode {
        "valid" => write_in(".", &package(false)),
        "invalid" => write_in(".", &package(true)),
        "many" => {
            write_in("a", &package(false));
            write_in("b", &package(false));
        }
        "none" => {}
        "exit" => {
            let code = flag("--exit")
                .or_else(|| env::var("FAKE_AGENT_EXIT").ok())
                .map_or(3, |code| code.parse().unwrap());
            eprintln!("stderr: fake agent");
            process::exit(code);
        }
        "sleep" => thread::sleep(LONG),
        "ignore-cancel" => {
            ignore_ctrl();
            let mut child = spawn_self("ignore-cancel-child", true);
            let _ = child.wait();
        }
        "ignore-cancel-child" => {
            ignore_ctrl();
            thread::sleep(LONG);
        }
        "tree" => {
            let _ = spawn_self("sleep", false).wait();
        }
        "two-manifests" => {
            let text = copied.unwrap_or_default();
            write_in("a", &text);
            write_in("b", &text);
        }
        _ => {
            if let Some(package) = &copied {
                let _ = fs::write("manifest.json", package);
            }
            for arg in &args {
                writeln!(out, "arg: {arg}").unwrap();
            }
            writeln!(out, "stdin: {stdin}").unwrap();
            let _ = out.flush();
            eprintln!("stderr: fake agent");
            let code = flag("--exit")
                .or_else(|| env::var("FAKE_AGENT_EXIT").ok())
                .map_or(0, |code| code.parse().unwrap());
            process::exit(code);
        }
    }
    eprintln!("stderr: fake agent");
}
