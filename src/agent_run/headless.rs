//! What a launcher-run Agent is told and where its package is looked for: the 「代跑模式」 section
//! appended to the filled prompt, the environment that lets it read the library through the CLI,
//! and the search for the `manifest.json` it leaves in the run directory.
use super::PROMPT;
use super::run::LOG;
use anyhow::Result;
use std::ffi::{OsStr, OsString};
use std::fs;
use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};
use windows_sys::Win32::Storage::FileSystem::FILE_ATTRIBUTE_REPARSE_POINT;

/// The package an Agent is asked to leave at the root of its run directory.
pub const MANIFEST: &str = "manifest.json";

/// Where one run's Agent works and which library it reads.
pub struct RunContext<'a> {
    pub run_dir: &'a Path,
    pub data_dir: &'a Path,
    /// The folder holding `game-launcher.exe`, put on the Agent's `PATH`.
    pub launcher_dir: &'a Path,
}

/// Everything one run is given: what the Agent is told and the environment that makes the
/// section's claims true. Built together so a run cannot be told about `PATH` and not be given it.
pub struct RunPlan {
    pub prompt: String,
    pub env: Vec<(OsString, OsString)>,
}

/// The filled template followed by the 「代跑模式」 section, and the extra environment. The filled
/// text is kept byte for byte, so the copied prompt and the run prompt differ only by the section.
/// Paths are made absolute: the Agent works in the run directory, so a relative library path would
/// be resolved there instead. `inherited_path` is the launcher's own `PATH`.
pub fn plan(filled: &str, context: &RunContext, inherited_path: Option<&OsStr>) -> Result<RunPlan> {
    let run_dir = std::path::absolute(context.run_dir)?;
    let data_dir = std::path::absolute(context.data_dir)?;
    let launcher = std::path::absolute(context.launcher_dir)?;
    let manifest = run_dir.join(MANIFEST);
    let prompt = section(
        filled,
        &run_dir.display().to_string(),
        &manifest.display().to_string(),
        &data_dir.display().to_string(),
        &launcher.display().to_string(),
    );
    // Joined, not spliced: a launcher folder holding `;` stays one entry.
    let mut entries = vec![launcher];
    entries.extend(inherited_path.into_iter().flat_map(std::env::split_paths));
    let env = vec![
        ("GAME_LAUNCHER_DATA_DIR".into(), data_dir.into_os_string()),
        ("PATH".into(), std::env::join_paths(entries)?),
    ];
    Ok(RunPlan { prompt, env })
}

fn section(filled: &str, run: &str, manifest: &str, data: &str, launcher: &str) -> String {
    let separator = if filled.is_empty() || filled.ends_with("\n\n") {
        ""
    } else if filled.ends_with('\n') {
        "\n"
    } else {
        "\n\n"
    };
    format!(
        "{filled}{separator}## 代跑模式

本节由启动器追加。本次任务由 GameLauncher 启动器代跑，运行期间无人在场，没有人能回答问题或给出授权。本节与上文冲突时，以本节为准。

- 上文「不写入任何清单文件」本次不适用：从候选里选排序第一的一个，按「导入清单」写成一个资源包，清单写到 `{manifest}`，包内其他文件放在同一目录。只写这一个 `manifest.json`。
- 上文「不自动下载任何文件」仍然有效：没有资源文件时，按仅有来源的写法用 `link` 类型（`files` 为空并提供 `sourceUrl`），或把秘籍原文写成 `text` 类型。
- 上文「等待用户明确授权」本次不适用：不要停下来提问或等待确认。无法确定的内容写进清单的 `notes` 或留空，然后继续。
- 不得执行 `game-launcher cheats import`，也不要用其他方式写入资源库。导入由玩家在启动器里查看校验结果后完成。
- 只在运行目录 `{run}` 内写文件；不要直接打开资源库目录里的文件。
- 读取资源库只用下列只读命令（`game-launcher` 已在 PATH 中）：
  - `game-launcher cheats list --json`
  - `game-launcher cheats info <资源ID> --json`
  - `game-launcher cheats missing --json`
  - `game-launcher cheats outdated --json`
  - `game-launcher cheats validate --manifest <路径> --json`
  - `game-launcher cheats prompts --template <模板> --game <游戏ID> --json`
- 资源库目录：`{data}`，环境变量 `GAME_LAUNCHER_DATA_DIR` 已指向它。启动器目录：`{launcher}`。
- 写完清单后用 `cheats validate` 自查。校验失败就修正清单，不要为了通过校验而编造内容。
- 候选表照常输出。输出的最后一行只打印清单的绝对路径：{manifest}
"
    )
}

/// The folder of the running launcher, which also holds `game-launcher.exe`.
pub fn launcher_dir() -> std::io::Result<PathBuf> {
    let exe = std::env::current_exe()?;
    exe.parent()
        .map(Path::to_owned)
        .ok_or_else(|| std::io::Error::other("无法确定启动器所在目录"))
}

/// What the run directory holds where its package should be.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Located {
    Found(PathBuf),
    /// No `manifest.json` within two levels. `seen` is what is there, relative to the run
    /// directory, so the summary can say what the Agent left instead.
    NoManifest {
        expected: PathBuf,
        seen: Vec<PathBuf>,
    },
    /// The run directory itself cannot be listed, so this is not the Agent's doing.
    Unreadable {
        expected: PathBuf,
        reason: String,
    },
    /// None at the root and more than one below it.
    Ambiguous {
        expected: PathBuf,
        candidates: Vec<PathBuf>,
    },
}

/// How far below the run directory a package is looked for: `run/a/b/manifest.json` at most.
const SEARCH_DEPTH: usize = 2;

/// Takes `run_dir/manifest.json` when it is there; otherwise the one `manifest.json` within two
/// levels below. Links are not followed, so nothing outside the run directory is taken.
pub fn locate_manifest(run_dir: &Path) -> Located {
    let expected = run_dir.join(MANIFEST);
    if fs::symlink_metadata(&expected).is_ok_and(|meta| {
        meta.file_type().is_file() && meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT == 0
    }) {
        return Located::Found(expected);
    }
    // The run directory always exists while a run is being judged; if it cannot be listed, say so
    // rather than blaming the Agent for leaving nothing there.
    if let Err(error) = fs::read_dir(run_dir) {
        return Located::Unreadable {
            expected,
            reason: error.to_string(),
        };
    }
    let mut candidates = Vec::new();
    let mut seen = Vec::new();
    scan(run_dir, Path::new(""), 0, &mut candidates, &mut seen);
    let order = |path: &PathBuf| path.to_string_lossy().to_lowercase();
    candidates.sort_by_key(order);
    seen.sort_by_key(order);
    match candidates.len() {
        0 => Located::NoManifest { expected, seen },
        1 => Located::Found(candidates.remove(0)),
        _ => Located::Ambiguous {
            expected,
            candidates,
        },
    }
}

fn scan(
    dir: &Path,
    relative: &Path,
    depth: usize,
    candidates: &mut Vec<PathBuf>,
    seen: &mut Vec<PathBuf>,
) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        if kind.is_file() && name.to_string_lossy().eq_ignore_ascii_case(MANIFEST) {
            candidates.push(entry.path());
            continue;
        }
        // The launcher's own files are no sign of what the Agent did.
        if depth == 0 && [PROMPT, LOG].iter().any(|own| name == *own) {
            continue;
        }
        let shown = relative.join(&name);
        if kind.is_dir() && depth < SEARCH_DEPTH {
            scan(&entry.path(), &shown, depth + 1, candidates, seen);
        }
        seen.push(shown);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::prompts::{self, Fields};

    fn context<'a>(root: &'a Path, run: &'a Path, launcher: &'a Path) -> RunContext<'a> {
        RunContext {
            run_dir: run,
            data_dir: root,
            launcher_dir: launcher,
        }
    }

    fn filled() -> String {
        let fields = Fields {
            game_name: "Example Game".into(),
            ..Fields::default()
        };
        prompts::fill(prompts::find("find-game-cheats").unwrap(), &fields)
    }

    #[test]
    fn the_run_prompt_is_the_copied_prompt_followed_by_the_headless_section() {
        let copied = filled();
        let plan = plan(
            &copied,
            &context(
                Path::new(r"D:\Data"),
                Path::new(r"D:\Data\agent-runs\20261216-143000-12"),
                Path::new(r"C:\Program Files\GameLauncher"),
            ),
            None,
        )
        .unwrap();
        let section = plan
            .prompt
            .strip_prefix(copied.as_str())
            .expect("前缀逐字节不变");
        assert!(!copied.contains("代跑模式"));
        assert!(section.contains("## 代跑模式"), "{section}");
        assert!(section.contains("以本节为准"), "{section}");
        assert!(section.contains("无人在场"), "{section}");
        let manifest = r"D:\Data\agent-runs\20261216-143000-12\manifest.json";
        assert!(section.contains(manifest), "{section}");
        assert!(section.contains("最后一行"), "{section}");
    }

    #[test]
    fn the_section_overrides_the_two_template_rules_a_run_cannot_follow_and_forbids_importing() {
        let template = prompts::find("find-game-cheats").unwrap().body;
        let prompt = plan(
            "",
            &context(
                Path::new("D:\\Data"),
                Path::new("D:\\Run"),
                Path::new("C:\\GL"),
            ),
            None,
        )
        .unwrap()
        .prompt;
        // Quoted as the template words them, so an edit to the template shows up here.
        for rule in ["不写入任何清单文件", "等待用户明确授权"] {
            assert!(template.contains(rule), "模板原文变了：{rule}");
            assert!(prompt.contains(&format!("「{rule}」")), "{prompt}");
        }
        assert!(
            prompt.contains("不得执行 `game-launcher cheats import`"),
            "{prompt}"
        );
    }

    #[test]
    fn only_read_commands_and_the_library_location_are_offered() {
        let prompt = plan(
            "",
            &context(
                Path::new(r"D:\My Data"),
                Path::new(r"D:\My Data\agent-runs\1"),
                Path::new(r"C:\Program Files\GameLauncher"),
            ),
            None,
        )
        .unwrap()
        .prompt;
        for command in ["list", "info", "missing", "outdated", "validate", "prompts"] {
            assert!(
                prompt.contains(&format!("`game-launcher cheats {command}")),
                "{command}: {prompt}"
            );
        }
        for write in ["cheats update", "cheats export", "cheats import --"] {
            assert!(!prompt.contains(write), "{write}: {prompt}");
        }
        assert!(prompt.contains(r"GAME_LAUNCHER_DATA_DIR"), "{prompt}");
        assert!(prompt.contains(r"D:\My Data"), "{prompt}");
        assert!(
            prompt.contains(r"C:\Program Files\GameLauncher"),
            "{prompt}"
        );
    }

    #[test]
    fn the_prompt_and_the_environment_come_from_one_call_so_they_agree() {
        let launcher = Path::new(r"C:\Program Files\GameLauncher");
        let run = Path::new(r"D:\My Data\agent-runs\1");
        let plan = plan(
            "填好的",
            &context(Path::new(r"D:\My Data"), run, launcher),
            Some(OsStr::new(r"C:\Windows;C:\Tools")),
        )
        .unwrap();
        let env: Vec<(OsString, OsString)> = plan.env.clone();
        assert_eq!(
            env,
            [
                ("GAME_LAUNCHER_DATA_DIR".into(), r"D:\My Data".into()),
                (
                    "PATH".into(),
                    r"C:\Program Files\GameLauncher;C:\Windows;C:\Tools".into()
                ),
            ]
        );
        // Everything the section promises is in the environment the same call hands the run.
        assert!(plan.prompt.contains(r"D:\My Data"), "{}", plan.prompt);
        assert!(plan.prompt.contains(launcher.to_str().unwrap()));
    }

    #[test]
    fn a_path_entry_holding_a_semicolon_stays_one_entry_and_the_inherited_path_survives() {
        let launcher = Path::new(r"C:\Tools;elsewhere\GameLauncher");
        let inherited = OsStr::new(r"C:\Windows;D:\Program Files (x86)\Steam");
        let with_inherited = plan(
            "",
            &context(Path::new(r"D:\Data"), Path::new(r"D:\Run"), launcher),
            Some(inherited),
        )
        .unwrap();
        let path = with_inherited
            .env
            .iter()
            .find(|(key, _)| key == "PATH")
            .map(|(_, value)| value.to_str().unwrap().to_owned())
            .unwrap();
        // Windows reads a quoted entry as one folder, so the `;` does not split it and every
        // inherited entry keeps its place after it.
        assert_eq!(
            path,
            r#""C:\Tools;elsewhere\GameLauncher";C:\Windows;D:\Program Files (x86)\Steam"#
        );
        let alone = plan(
            "",
            &context(Path::new(r"D:\Data"), Path::new(r"D:\Run"), launcher),
            None,
        )
        .unwrap();
        let path = alone.env.iter().find(|(key, _)| key == "PATH").unwrap();
        assert_eq!(path.1, r#""C:\Tools;elsewhere\GameLauncher""#);
        assert!(
            path.1
                .to_str()
                .unwrap()
                .contains(r"C:\Tools;elsewhere\GameLauncher")
        );
    }

    #[test]
    fn the_agent_is_given_absolute_paths_whatever_the_caller_passed() {
        let run = plan(
            "",
            &RunContext {
                run_dir: Path::new("runs/1"),
                data_dir: Path::new("data"),
                launcher_dir: Path::new("bin"),
            },
            None,
        )
        .unwrap();
        // The Agent works in the run directory, so a relative library path would land there.
        let manifest = std::path::absolute("runs/1").unwrap().join(MANIFEST);
        assert!(
            run.prompt.contains(manifest.to_str().unwrap()),
            "{}",
            run.prompt
        );
        for (key, value) in &run.env {
            assert!(
                run.prompt.contains(key.to_string_lossy().as_ref()),
                "{key:?}"
            );
            assert!(
                Path::new(value).is_absolute(),
                "{}",
                value.to_string_lossy()
            );
        }
    }

    fn touch(path: &Path) -> PathBuf {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, "{}").unwrap();
        path.to_owned()
    }

    #[test]
    fn a_manifest_at_the_root_one_or_two_levels_down_is_found() {
        for place in [
            "manifest.json",
            r"pkg\manifest.json",
            r"out\pkg\manifest.json",
        ] {
            let run = tempfile::tempdir().unwrap();
            touch(&run.path().join("prompt.md"));
            let manifest = touch(&run.path().join(place));
            assert_eq!(
                locate_manifest(run.path()),
                Located::Found(manifest),
                "{place}"
            );
        }
    }

    #[test]
    fn the_root_manifest_wins_over_any_found_deeper() {
        let run = tempfile::tempdir().unwrap();
        let root = touch(&run.path().join("manifest.json"));
        touch(&run.path().join(r"a\manifest.json"));
        touch(&run.path().join(r"b\manifest.json"));
        assert_eq!(locate_manifest(run.path()), Located::Found(root));
    }

    #[test]
    fn deeper_manifests_and_look_alikes_are_not_taken_for_the_package() {
        let run = tempfile::tempdir().unwrap();
        touch(&run.path().join("agent.log"));
        touch(&run.path().join(r"a\b\c\manifest.json"));
        touch(&run.path().join(r"a\manifest.json.bak"));
        std::fs::create_dir_all(run.path().join(r"x\manifest.json")).unwrap();
        match locate_manifest(run.path()) {
            Located::NoManifest { expected, seen } => {
                assert_eq!(expected, run.path().join("manifest.json"));
                let mut seen: Vec<_> = seen.iter().map(|p| p.display().to_string()).collect();
                seen.sort();
                assert_eq!(
                    seen,
                    [
                        "a",
                        r"a\b",
                        r"a\b\c",
                        r"a\manifest.json.bak",
                        "x",
                        r"x\manifest.json"
                    ]
                );
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn more_than_one_manifest_below_the_root_is_ambiguous_and_lists_each() {
        let run = tempfile::tempdir().unwrap();
        let first = touch(&run.path().join(r"a\manifest.json"));
        let second = touch(&run.path().join(r"b\c\MANIFEST.JSON"));
        match locate_manifest(run.path()) {
            Located::Ambiguous {
                expected,
                candidates,
            } => {
                assert_eq!(expected, run.path().join("manifest.json"));
                assert_eq!(candidates, [first, second]);
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn an_empty_run_directory_has_no_manifest_and_one_that_cannot_be_listed_says_so() {
        let run = tempfile::tempdir().unwrap();
        assert_eq!(
            locate_manifest(run.path()),
            Located::NoManifest {
                expected: run.path().join("manifest.json"),
                seen: vec![],
            }
        );
        // Removed, or blocked by an ACL: not the Agent's doing, so the summary must not say it
        // left nothing.
        let missing = run.path().join("gone");
        match locate_manifest(&missing) {
            Located::Unreadable { expected, reason } => {
                assert_eq!(expected, missing.join("manifest.json"));
                assert!(!reason.is_empty());
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn a_symlink_or_reparse_point_root_manifest_is_not_followed() {
        let outside = tempfile::tempdir().unwrap();
        let target = touch(&outside.path().join("manifest.json"));
        let run = tempfile::tempdir().unwrap();
        let link = run.path().join("manifest.json");
        match std::os::windows::fs::symlink_file(&target, &link) {
            Ok(()) => {
                let located = locate_manifest(run.path());
                assert_ne!(located, Located::Found(link));
            }
            Err(error) if error.raw_os_error() == Some(1314) => {
                // Unprivileged Windows environment without Developer Mode cannot create symlinks;
                // verify non-regular directory junctions still fail the root fast path.
                let nested_target = outside.path().join("dir");
                touch(&nested_target.join("manifest.json"));
                let junction = run.path().join("manifest.json");
                let status = std::process::Command::new("cmd")
                    .args(["/C", "mklink", "/J"])
                    .arg(&junction)
                    .arg(&nested_target)
                    .status()
                    .unwrap();
                assert!(status.success());
                let located = locate_manifest(run.path());
                assert_ne!(located, Located::Found(junction));
            }
            Err(error) => panic!("unexpected symlink error: {error}"),
        }
    }
}
