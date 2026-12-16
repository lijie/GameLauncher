//! A harmless stand-in for an Agent CLI, used only by tests. `FAKE_AGENT_MODE` picks what it does:
//!
//! - `echo` (default): prints its arguments and stdin to stdout, a line to stderr, then exits
//!   with `FAKE_AGENT_EXIT` (default 0).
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
    match env::var("FAKE_AGENT_MODE").as_deref().unwrap_or("echo") {
        "sleep" => thread::sleep(Duration::from_secs(600)),
        "tree" => {
            let mut child = process::Command::new(env::current_exe().unwrap())
                .env("FAKE_AGENT_MODE", "sleep")
                .spawn()
                .unwrap();
            let _ = child.wait();
        }
        _ => {
            let mut stdin = String::new();
            let _ = io::stdin().read_to_string(&mut stdin);
            let mut out = io::stdout();
            for arg in env::args().skip(1) {
                writeln!(out, "arg: {arg}").unwrap();
            }
            writeln!(out, "stdin: {stdin}").unwrap();
            eprintln!("stderr: fake agent");
            let code = env::var("FAKE_AGENT_EXIT").map_or(0, |code| code.parse().unwrap());
            process::exit(code);
        }
    }
}
