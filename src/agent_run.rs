//! Launcher-run external Agents: the local command template, where Agents are installed, and
//! (in `run`) one run's lifecycle. Only `run` starts a process.
use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::{env, fs, io};

mod headless;
pub use headless::{
    Located, MANIFEST, RunContext, RunPlan, launcher_dir, locate_manifest, plan,
};

mod run;
pub use run::{
    Busy, CANCELLED_EXIT_CODE, Canceller, DEFAULT_TIMEOUT, Ended, Prepared, Run, RunRequest,
    Status, TIMEOUT_EXIT_CODE, install_ctrl_c, prepare, spawn_prepared, start,
};

const SETTINGS: &str = "agent.json";
const PROMPT: &str = "prompt.md";
const PLACEHOLDER: &str = "{prompt}";

/// The shipped template, shown as 「示例，未验证」 until the player saves their own.
pub const EXAMPLE_COMMAND: &str = "codex exec --skip-git-repo-check -";

/// The command template the launcher would run on this device.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CommandTemplate {
    pub command: String,
    /// True when this is the shipped example rather than one the player saved.
    pub example: bool,
}

impl CommandTemplate {
    fn example() -> Self {
        Self {
            command: EXAMPLE_COMMAND.into(),
            example: true,
        }
    }
}

/// What `agent.json` holds. Local to this device; never synced.
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Settings {
    command: String,
}

/// Reads `agent.json` from the data directory. Never fails: anything unusable reads as the example.
pub fn load_template(data_dir: &Path) -> CommandTemplate {
    let settings = match fs::read(data_dir.join(SETTINGS)) {
        Ok(bytes) => serde_json::from_slice::<Settings>(&bytes),
        Err(error) if error.kind() == io::ErrorKind::NotFound => return CommandTemplate::example(),
        Err(error) => {
            log::warn!(target: "agent", "agent.json 无法读取，使用示例模板 error={error}");
            return CommandTemplate::example();
        }
    };
    match settings {
        Ok(settings) if !settings.command.trim().is_empty() => CommandTemplate {
            command: settings.command,
            example: false,
        },
        Ok(_) => CommandTemplate::example(),
        Err(error) => {
            log::warn!(target: "agent", "agent.json 无效，使用示例模板 error={error}");
            CommandTemplate::example()
        }
    }
}

/// Stores the player's command template in `agent.json`.
pub fn save_command(data_dir: &Path, command: &str) -> Result<()> {
    fs::create_dir_all(data_dir)?;
    let mut temp = tempfile::NamedTempFile::new_in(data_dir)?;
    serde_json::to_writer(
        &mut temp,
        &Settings {
            command: command.into(),
        },
    )?;
    temp.persist(data_dir.join(SETTINGS))?;
    Ok(())
}

/// What the launcher will start for one run, split without a shell.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Invocation {
    pub program: String,
    pub args: Vec<String>,
    /// True when the template has no `{prompt}`, so the prompt goes to the Agent's stdin.
    pub via_stdin: bool,
    /// The absolute path of `prompt.md` inside the run directory.
    pub prompt_path: PathBuf,
}

/// Splits a command template for the run directory `run_dir`. Only the first `{prompt}` among
/// the arguments is replaced, after splitting, so the path stays one argument and is never
/// scanned again; any later `{prompt}` is passed through as text.
pub fn invocation(command: &str, run_dir: &Path) -> Result<Invocation> {
    let prompt = std::path::absolute(run_dir.join(PROMPT))?;
    let mut words = split_command_line(command).into_iter();
    let Some(program) = words.next() else {
        bail!("命令模板为空");
    };
    let mut args: Vec<String> = words.collect();
    let via_stdin = match args.iter_mut().find(|arg| arg.contains(PLACEHOLDER)) {
        Some(arg) => {
            let path = prompt.to_str().context("运行目录路径不是有效的 Unicode")?;
            *arg = arg.replacen(PLACEHOLDER, path, 1);
            false
        }
        None => true,
    };
    Ok(Invocation {
        program,
        args,
        via_stdin,
        prompt_path: prompt,
    })
}

fn is_blank(c: char) -> bool {
    c == ' ' || c == '\t'
}

/// Splits by the post-2008 Microsoft C runtime rules (program name without escapes; `""` inside
/// quotes is a literal quote and stays quoted). Shell characters such as
/// `&`, `|` and `>` are ordinary text because no shell is involved.
fn split_command_line(line: &str) -> Vec<String> {
    let mut chars = line.trim_start_matches(is_blank).chars().peekable();
    let mut words = Vec::new();
    if chars.peek().is_none() {
        return words;
    }
    // The program name: quotes group, backslashes are literal.
    let mut program = String::new();
    let mut quoted = false;
    while let Some(c) = chars.next_if(|&c| quoted || !is_blank(c)) {
        match c {
            '"' => quoted = !quoted,
            c => program.push(c),
        }
    }
    words.push(program);
    loop {
        while chars.next_if(|&c| is_blank(c)).is_some() {}
        if chars.peek().is_none() {
            return words;
        }
        let mut word = String::new();
        let mut quoted = false;
        while let Some(c) = chars.next_if(|&c| quoted || !is_blank(c)) {
            match c {
                '\\' => {
                    let mut slashes = 1;
                    while chars.next_if_eq(&'\\').is_some() {
                        slashes += 1;
                    }
                    if chars.peek() == Some(&'"') {
                        word.extend(std::iter::repeat_n('\\', slashes / 2));
                        if slashes % 2 == 1 {
                            chars.next();
                            word.push('"');
                        }
                    } else {
                        word.extend(std::iter::repeat_n('\\', slashes));
                    }
                }
                '"' if quoted && chars.peek() == Some(&'"') => {
                    chars.next();
                    word.push('"');
                }
                '"' => quoted = !quoted,
                c => word.push(c),
            }
        }
        words.push(word);
    }
}

/// An Agent CLI that some install puts in a known place, with an unverified way to run it.
struct KnownAgent {
    name: &'static str,
    args: &'static str,
}

const KNOWN_AGENTS: [KnownAgent; 2] = [
    KnownAgent {
        name: "codex",
        args: "exec --skip-git-repo-check -",
    },
    KnownAgent {
        name: "claude",
        args: "-p --permission-mode acceptEdits",
    },
];

/// Where installers usually put Agent CLIs. Filled from the environment by `detect`.
#[derive(Debug, Default)]
pub struct Locations {
    /// The `PATH` directories, in order.
    pub path: Vec<PathBuf>,
    /// `%APPDATA%`, whose `npm` folder holds global npm shims.
    pub app_data: Option<PathBuf>,
    /// `%LOCALAPPDATA%`, whose `Programs` folder holds per-user installs.
    pub local_app_data: Option<PathBuf>,
    /// `%USERPROFILE%`, whose `.local\bin` folder holds standalone installs.
    pub user_profile: Option<PathBuf>,
}

/// An Agent file found on disk, offered for the player to fill in. Never chosen or run here.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Suggestion {
    pub agent: &'static str,
    pub path: PathBuf,
    /// A command template that runs this file. Unverified, like the shipped example.
    pub command: String,
}

/// Looks for known Agent files. Reads the file system only; finding nothing is an empty list.
pub fn detect_in(locations: &Locations) -> Vec<Suggestion> {
    let mut found = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for directory in search_directories(locations) {
        // A relative entry would resolve against whatever the current directory happens to be.
        if !directory.is_absolute() {
            continue;
        }
        for agent in &KNOWN_AGENTS {
            for extension in ["exe", "cmd"] {
                let path = directory.join(format!("{}.{extension}", agent.name));
                if path.is_file() && seen.insert(path.to_string_lossy().to_lowercase()) {
                    found.push(Suggestion {
                        agent: agent.name,
                        command: format!("\"{}\" {}", path.display(), agent.args),
                        path,
                    });
                }
            }
        }
    }
    found
}

/// Looks in the current environment's install locations.
pub fn detect() -> Vec<Suggestion> {
    let folder = |name| env::var_os(name).map(PathBuf::from);
    detect_in(&Locations {
        path: env::var_os("PATH")
            .map(|path| env::split_paths(&path).collect())
            .unwrap_or_default(),
        app_data: folder("APPDATA"),
        local_app_data: folder("LOCALAPPDATA"),
        user_profile: folder("USERPROFILE"),
    })
}

fn search_directories(locations: &Locations) -> Vec<PathBuf> {
    let mut directories = locations.path.clone();
    if let Some(app_data) = &locations.app_data {
        directories.push(app_data.join("npm"));
    }
    if let Some(local) = &locations.local_app_data {
        let mut installs: Vec<PathBuf> = fs::read_dir(local.join("Programs"))
            .into_iter()
            .flatten()
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| path.is_dir())
            .collect();
        installs.sort_by_key(|path| path.to_string_lossy().to_lowercase());
        for install in installs {
            directories.push(install.join("bin"));
            directories.push(install);
        }
    }
    if let Some(profile) = &locations.user_profile {
        directories.push(profile.join(r".local\bin"));
    }
    directories
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_settings_fall_back_to_the_unverified_example() {
        let data = tempfile::tempdir().unwrap();
        let template = load_template(data.path());
        assert_eq!(template.command, "codex exec --skip-git-repo-check -");
        assert!(template.example);
    }

    #[test]
    fn a_saved_command_is_read_back_as_the_players_own() {
        let data = tempfile::tempdir().unwrap();
        save_command(data.path(), r#""C:\Tools\my agent.exe" run {prompt}"#).unwrap();
        let template = load_template(data.path());
        assert_eq!(template.command, r#""C:\Tools\my agent.exe" run {prompt}"#);
        assert!(!template.example);
    }

    #[test]
    fn unusable_settings_fall_back_to_the_example_without_an_error() {
        for contents in [
            "",
            r#"{"command":"codex","model":"x"}"#,
            r#"{"command":42}"#,
            r#"{"command":["codex"]}"#,
            "{not json",
            r#"{"command":"   "}"#,
            "{}",
        ] {
            let data = tempfile::tempdir().unwrap();
            fs::write(data.path().join("agent.json"), contents).unwrap();
            assert_eq!(
                load_template(data.path()),
                CommandTemplate {
                    command: "codex exec --skip-git-repo-check -".into(),
                    example: true,
                },
                "{contents}"
            );
        }
    }

    fn strings(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| value.to_string()).collect()
    }

    #[test]
    fn a_template_without_a_placeholder_feeds_the_prompt_on_stdin() {
        let run = tempfile::tempdir().unwrap();
        let invocation = invocation("codex  exec\t--skip-git-repo-check -", run.path()).unwrap();
        assert_eq!(invocation.program, "codex");
        assert_eq!(
            invocation.args,
            strings(&["exec", "--skip-git-repo-check", "-"])
        );
        assert!(invocation.via_stdin);
        assert_eq!(invocation.prompt_path, run.path().join("prompt.md"));
    }

    fn split(command: &str) -> Vec<String> {
        let run = tempfile::tempdir().unwrap();
        let invocation = invocation(command, run.path()).unwrap();
        let mut words = vec![invocation.program];
        words.extend(invocation.args);
        words
    }

    #[test]
    fn arguments_follow_the_windows_command_line_rules() {
        // Rows of Microsoft's "Parsing C++ command-line arguments" table, after a program name.
        assert_eq!(split(r#"x "abc" d e"#), strings(&["x", "abc", "d", "e"]));
        assert_eq!(
            split(r#"x a\\b d"e f"g h"#),
            strings(&["x", r"a\\b", "de fg", "h"])
        );
        assert_eq!(
            split(r#"x a\\\"b c d"#),
            strings(&["x", r#"a\"b"#, "c", "d"])
        );
        assert_eq!(
            split(r#"x a\\\\"b c" d e"#),
            strings(&["x", r"a\\b c", "d", "e"])
        );
        assert_eq!(split(r#"x a"b"" c d"#), strings(&["x", r#"ab" c d"#]));
        assert_eq!(split(r#"x """#), strings(&["x", ""]));
    }

    #[test]
    fn a_quoted_program_path_keeps_its_spaces_and_backslashes() {
        assert_eq!(
            split(r#""C:\Program Files\My Agent\agent.exe" exec "D:\out dir\\""#),
            strings(&[
                r"C:\Program Files\My Agent\agent.exe",
                "exec",
                r"D:\out dir\"
            ]),
        );
        // The program name has no escapes: a backslash before a quote stays a backslash.
        assert_eq!(
            split(r#""C:\agents\"x run"#),
            strings(&[r"C:\agents\x", "run"])
        );
    }

    #[test]
    fn shell_characters_are_passed_through_as_text() {
        assert_eq!(
            split(r#"agent a&b | c > out.txt "x & y" ^ %PATH% 2>&1"#),
            strings(&[
                "agent", "a&b", "|", "c", ">", "out.txt", "x & y", "^", "%PATH%", "2>&1"
            ]),
        );
    }

    #[test]
    fn the_first_prompt_placeholder_becomes_the_prompt_file_in_the_run_directory() {
        let root = tempfile::tempdir().unwrap();
        // A run directory whose own path contains spaces and the placeholder text.
        let run = root.path().join("run {prompt} 1");
        let invocation = invocation(r#"agent --file={prompt} {prompt} -"#, &run).unwrap();
        let prompt = run.join("prompt.md").to_str().unwrap().to_owned();
        assert_eq!(invocation.program, "agent");
        assert_eq!(
            invocation.args,
            vec![format!("--file={prompt}"), "{prompt}".into(), "-".into()]
        );
        assert!(!invocation.via_stdin);
        assert_eq!(invocation.prompt_path, run.join("prompt.md"));
    }

    #[test]
    fn a_relative_run_directory_still_yields_an_absolute_prompt_path() {
        let invocation = invocation("agent {prompt}", Path::new("runs/1")).unwrap();
        assert!(invocation.prompt_path.is_absolute());
        assert!(invocation.prompt_path.ends_with(r"runs\1\prompt.md"));
        assert_eq!(
            invocation.args,
            vec![invocation.prompt_path.to_str().unwrap().to_owned()]
        );
    }

    #[test]
    fn a_blank_template_cannot_be_run() {
        assert!(invocation("  \t ", Path::new("run")).is_err());
    }

    fn touch(path: &Path) -> PathBuf {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, "").unwrap();
        path.to_owned()
    }

    #[test]
    fn an_npm_install_is_suggested_with_a_command_that_runs_that_file() {
        let root = tempfile::tempdir().unwrap();
        let app_data = root.path().join("App Data");
        let shim = touch(&app_data.join(r"npm\codex.cmd"));
        let found = detect_in(&Locations {
            app_data: Some(app_data),
            ..Locations::default()
        });
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].agent, "codex");
        assert_eq!(found[0].path, shim);
        let run = invocation(&found[0].command, root.path()).unwrap();
        assert_eq!(Path::new(&run.program), shim);
        assert_eq!(run.args, strings(&["exec", "--skip-git-repo-check", "-"]));
    }

    #[test]
    fn every_known_location_is_searched_in_order_and_each_file_is_offered_once() {
        let root = tempfile::tempdir().unwrap();
        let bin = root.path().join("bin");
        let tools = root.path().join("tools");
        let local = root.path().join("Local");
        let profile = root.path().join("me");
        let path_exe = touch(&bin.join("codex.exe"));
        let path_cmd = touch(&bin.join("codex.cmd"));
        fs::create_dir_all(tools.join("claude.exe")).unwrap(); // a folder, not an Agent
        touch(&tools.join("unrelated.exe"));
        let programs = touch(&local.join(r"Programs\Claude Code\claude.exe"));
        let programs_bin = touch(&local.join(r"Programs\codex\bin\codex.exe"));
        let standalone = touch(&profile.join(r".local\bin\claude.exe"));

        let found = detect_in(&Locations {
            path: vec![
                bin.clone(),
                tools,
                root.path().join("missing"),
                PathBuf::from(bin.to_str().unwrap().to_uppercase()),
            ],
            app_data: Some(root.path().join("no app data")),
            local_app_data: Some(local),
            user_profile: Some(profile),
        });
        let found: Vec<_> = found.iter().map(|s| (s.agent, s.path.clone())).collect();
        assert_eq!(
            found,
            vec![
                ("codex", path_exe),
                ("codex", path_cmd),
                ("claude", programs),
                ("codex", programs_bin),
                ("claude", standalone),
            ]
        );
    }

    #[test]
    fn nothing_installed_is_an_empty_list() {
        let root = tempfile::tempdir().unwrap();
        assert!(detect_in(&Locations::default()).is_empty());
        assert!(
            detect_in(&Locations {
                path: vec![root.path().to_owned(), PathBuf::new()],
                app_data: Some(root.path().join("a")),
                local_app_data: Some(root.path().join("b")),
                user_profile: Some(root.path().join("c")),
            })
            .is_empty()
        );
    }
}
