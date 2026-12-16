//! A harmless stand-in for an Agent CLI, used only by tests.
//!
//! `--manifest <file>` names a package to leave in the run directory: its text is copied to
//! `manifest.json`, as an Agent finishing its task would. `--exit <code>` sets the return code for
//! this one copy, which keeps a test's process environment untouched. `--mode <mode>` or
//! `FAKE_AGENT_MODE` picks the behaviour:
//!
//! - `echo` (default): copies `--manifest`, prints its arguments and stdin to stdout, a line to
//!   stderr, then exits with `--exit`, else `FAKE_AGENT_EXIT` (default 0).
//! - `two-manifests`: copies `--manifest` to `a/manifest.json` and `b/manifest.json`, as an Agent
//!   that could not decide where its package goes.
//! - `sleep`: waits ten minutes, long past any test timeout.
//! - `tree`: starts a `sleep` copy of itself and waits for it.
//!
//! Every copy first writes `pid-<pid>` into its working directory so tests can check that the
//! whole tree is gone.
use std::io::{Read, Write};
use std::time::Duration;
use std::{env, fs, io, process, thread};

fn main() {
    let _ = fs::write(format!("pid-{}", process::id()), "");
    let args: Vec<String> = env::args().skip(1).collect();
    let flag = |name: &str| {
        args.windows(2)
            .find(|pair| pair[0] == name)
            .map(|pair| pair[1].clone())
    };
    let package = flag("--manifest").map(|path| fs::read_to_string(path).unwrap_or_default());
    let mode = flag("--mode").or_else(|| env::var("FAKE_AGENT_MODE").ok());
    match mode.as_deref().unwrap_or("echo") {
        "sleep" => thread::sleep(Duration::from_secs(600)),
        "tree" => {
            let mut child = process::Command::new(env::current_exe().unwrap())
                .env("FAKE_AGENT_MODE", "sleep")
                .spawn()
                .unwrap();
            let _ = child.wait();
        }
        "two-manifests" => {
            let text = package.unwrap_or_default();
            for folder in ["a", "b"] {
                let _ = fs::create_dir_all(folder);
                let _ = fs::write(format!("{folder}/manifest.json"), &text);
            }
        }
        _ => {
            if let Some(package) = &package {
                let _ = fs::write("manifest.json", package);
            }
            let mut stdin = String::new();
            let _ = io::stdin().read_to_string(&mut stdin);
            let mut out = io::stdout();
            for arg in &args {
                writeln!(out, "arg: {arg}").unwrap();
            }
            writeln!(out, "stdin: {stdin}").unwrap();
            eprintln!("stderr: fake agent");
            let code = flag("--exit")
                .or_else(|| env::var("FAKE_AGENT_EXIT").ok())
                .map_or(0, |code| code.parse().unwrap());
            process::exit(code);
        }
    }
}
