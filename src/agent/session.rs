//! One launcher-run Agent as the cheats page drives it: the command line shown before 「运行」, the
//! run itself in the background, and the summary left behind. The run lock, the run directory and
//! the process tree stay in `agent_run`; nothing here imports, trusts or keeps the library open.
use super::{Filled, Report, RUNNABLE, run_report};
use crate::agent_run;
use serde::Serialize;
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;

/// How many lines of the log the summary shows; the CLI prints the same tail.
pub const TAIL: usize = 20;

/// Where the run is, as the page draws it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    /// Nothing prepared, nothing running.
    Idle,
    /// The command line is shown; 「运行」 starts it and 「取消」 gives it up.
    Prepared,
    Running,
    /// How it ended is in the summary.
    Finished,
}

/// The run as the page draws it. Every field reads whatever the phase, so no ending leaves an
/// empty panel.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct View {
    pub phase: Phase,
    /// The game this run is for, so only its import entry is greyed out.
    pub game: Option<i64>,
    pub template: String,
    /// The complete command line: what runs, with the words and quoting the run itself uses.
    pub command: String,
    /// The prompt is fed on stdin rather than by path, because the template has no `{prompt}`.
    pub via_stdin: bool,
    pub prompt_path: Option<PathBuf>,
    pub run_dir: Option<PathBuf>,
    pub log_path: Option<PathBuf>,
    pub timeout_ms: u64,
    /// The last lines of `agent.log`, oldest first.
    pub log_tail: Vec<String>,
    /// How it ended. Absent until it has ended.
    pub status: Option<&'static str>,
    pub exit_code: Option<i32>,
    pub duration_ms: Option<u64>,
    pub manifest_path: Option<PathBuf>,
    /// The package as `cheats validate` judged it. Absent when there was none to judge.
    pub validation: Option<Value>,
    /// True only when a package exists and passed validation, so the page may offer the import
    /// preview. Importing is still the player's click, in the existing panel.
    pub can_import: bool,
    /// One actionable sentence for the current phase; never empty once a run has finished.
    pub hint: String,
    /// A warning that does not stop the run, such as the shipped example template.
    pub notice: Option<String>,
    /// Why the run could not be prepared or started.
    pub error: Option<String>,
}

/// A prepared run this launcher holds until the player starts or gives it up.
struct Ready {
    view: View,
    prepared: agent_run::Prepared,
    data_dir: PathBuf,
    /// The game as the prompt filled it, so the summary names it the same way.
    entry: Value,
    cancel: agent_run::Canceller,
}

/// The one run this launcher holds.
enum Held {
    /// Waiting for 「运行」: the run directory and the command line are fixed.
    Ready(Ready),
    /// Started; the waiting thread replaces this with `Finished`.
    Running {
        view: View,
        cancel: agent_run::Canceller,
    },
    /// A summary, kept until the next preparation or a discard.
    Finished(View),
}

impl Held {
    fn view(&self) -> &View {
        match self {
            Held::Ready(ready) => &ready.view,
            Held::Running { view, .. } | Held::Finished(view) => view,
        }
    }
}

/// The one run this launcher holds. A second launcher process has its own; the run lock in
/// `agent_run` still allows only one at a time on the device.
static SESSION: Mutex<Option<Held>> = Mutex::new(None);

fn held() -> MutexGuard<'static, Option<Held>> {
    SESSION.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The default timeout the launcher runs with, so the page can say how long it waits.
pub fn timeout() -> Duration {
    agent_run::DEFAULT_TIMEOUT
}

/// What the page shows now. A running run has its log re-read, so the tail follows the Agent.
/// The read happens after the lock is released: a poll every few hundred milliseconds must never
/// queue behind a file read, nor keep `start` or `cancel` waiting on one.
pub fn view() -> View {
    let (mut shown, running) = {
        let slot = held();
        match slot.as_ref() {
            Some(held @ Held::Running { .. }) => (held.view().clone(), Some(held.view().log_path.clone())),
            Some(held) => (held.view().clone(), None),
            None => (idle(), None),
        }
    };
    if let Some(Some(log)) = running {
        shown.log_tail = super::log_tail(&log, TAIL);
    }
    shown
}

/// A launcher with no run: no command, nothing to import, and the default timeout.
fn idle() -> View {
    View {
        phase: Phase::Idle,
        game: None,
        template: RUNNABLE.into(),
        command: String::new(),
        via_stdin: false,
        prompt_path: None,
        run_dir: None,
        log_path: None,
        timeout_ms: timeout().as_millis() as u64,
        log_tail: Vec::new(),
        status: None,
        exit_code: None,
        duration_ms: None,
        manifest_path: None,
        validation: None,
        can_import: false,
        hint: String::new(),
        notice: None,
        error: None,
    }
}

/// Fills one game's prompt, prepares its run directory and shows the command line that would run,
/// without starting anything. A run already in progress is left alone and returned as it is.
pub fn prepare(data_dir: &Path, game: i64) -> View {
    prepare_within(data_dir, game, timeout())
}

/// [`prepare`] with a run that is ended after `limit` rather than the default timeout.
pub fn prepare_within(data_dir: &Path, game: i64, limit: Duration) -> View {
    let mut slot = held();
    if let Some(held @ Held::Running { .. }) = slot.as_ref() {
        return held.view().clone();
    }
    // A preparation that was never started leaves its directory behind; take it with us.
    if let Some(old) = slot.take() {
        remove_dir(old.view().run_dir.as_deref());
    }
    // The library is open only long enough to fill the prompt, never while an Agent runs.
    let (filled, entry) = match super::fill_run(data_dir, game) {
        Ok(Filled::Ready { text, game }) => (text, game),
        Ok(Filled::Refused(report)) => {
            let mut refused = refusal(Some(game), refusal_message(&report));
            refused.hint = game_hint(&report);
            *slot = Some(Held::Finished(refused.clone()));
            return refused;
        }
        Err(error) => {
            let mut refused = refusal(Some(game), format!("{error:#}"));
            refused.hint = "读不到游戏库。请关闭其他占用游戏库的程序后重试。".into();
            *slot = Some(Held::Finished(refused.clone()));
            return refused;
        }
    };
    drop(slot);
    let template = agent_run::load_template(data_dir);
    let cancel = agent_run::Canceller::default();
    let prepared = match agent_run::prepare(agent_run::RunRequest {
        data_dir,
        game,
        command: &template.command,
        prompt: &filled,
        timeout: limit,
        env: Vec::new(),
        headless: true,
        cancel: cancel.clone(),
    }) {
        Ok(prepared) => prepared,
        Err(error) => {
            let mut view = refusal(Some(game), format!("{error:#}"));
            view.hint = "无法准备运行目录。请检查数据目录是否可写，然后重试。".into();
            *held() = Some(Held::Finished(view.clone()));
            return view;
        }
    };
    let invocation = prepared.invocation();
    let mut view = idle();
    view.phase = Phase::Prepared;
    view.game = Some(game);
    view.command = command_line(&invocation.program, &invocation.args);
    view.via_stdin = invocation.via_stdin;
    view.prompt_path = Some(invocation.prompt_path.clone());
    view.log_path = Some(prepared.log_path());
    view.run_dir = Some(prepared.dir().to_owned());
    view.timeout_ms = limit.as_millis() as u64;
    let wait = if limit < Duration::from_secs(60) {
        format!("{} 秒", limit.as_secs().max(1))
    } else {
        format!("{} 分钟", limit.as_secs().div_ceil(60))
    };
    view.hint = format!("点「运行」即确认，最多等待 {wait}，期间可以取消。");
    if template.example {
        view.notice = Some("命令模板是随附的示例，未经验证；可在设置里填写你的 Agent。".into());
    }
    *held() = Some(Held::Ready(Ready {
        view: view.clone(),
        prepared,
        data_dir: data_dir.to_owned(),
        entry,
        cancel,
    }));
    view
}

/// A summary that is never blank: what happened and what the player can do next. The caller
/// replaces `hint`, because only it knows why the run was refused.
fn refusal(game: Option<i64>, message: String) -> View {
    let mut view = idle();
    view.phase = Phase::Finished;
    view.game = game;
    view.status = Some("failed");
    view.error = Some(message);
    view
}

/// The sentence to show when the library would not fill a prompt, said in terms the player acts on.
fn game_hint(report: &Report) -> String {
    match report.errors.first().map(|problem| problem.code) {
        Some("game_not_found") => "这款游戏不在游戏库里。刷新游戏库后重新选择，再试一次。".into(),
        _ => "无法为这款游戏填写提示词。刷新游戏库后重试；复制提示词的做法始终可用。".into(),
    }
}

/// The message to carry as the run's error, taken from the refusal the library reported.
fn refusal_message(report: &Report) -> String {
    report
        .errors
        .first()
        .map_or_else(|| "无法填写提示词".into(), |problem| problem.message.clone())
}

/// Starts the prepared run on a background thread, so the page stays usable while it runs. The
/// end is read back with [`view`]. A launcher with nothing prepared is returned as it is.
pub fn start() -> View {
    let mut slot = held();
    let Some(Held::Ready(Ready {
        mut view,
        prepared,
        data_dir,
        entry,
        cancel,
    })) = slot.take()
    else {
        return slot.as_ref().map_or_else(idle, |held| held.view().clone());
    };
    view.phase = Phase::Running;
    view.notice = None;
    view.hint = "运行中，可以取消。结束后这里会显示摘要。".into();
    let started = view.clone();
    *slot = Some(Held::Running {
        view,
        cancel: cancel.clone(),
    });
    drop(slot);
    let drawing = started.clone();
    std::thread::spawn(move || {
        let finished = match agent_run::spawn_prepared(prepared) {
            Ok(run) => {
                let run_dir = run.dir().to_owned();
                let log_path = run.log_path();
                let ended = run.wait();
                let report = run_report(&data_dir, RUNNABLE, entry, &run_dir, &log_path, &ended);
                summary(&drawing, &run_dir, &log_path, &ended, &report)
            }
            Err(error) => unable_to_start(&drawing, &error),
        };
        *held() = Some(Held::Finished(finished));
    });
    started
}

/// Ends the run, or gives up a preparation and removes its directory.
pub fn cancel() {
    let mut slot = held();
    match slot.take() {
        // Never started: no tree to end, and the directory goes with it.
        Some(Held::Ready(ready)) => {
            let dir = ready.prepared.dir().to_owned();
            drop(ready.prepared);
            remove_dir(Some(&dir));
            let mut view = ready.view;
            view.phase = Phase::Finished;
            view.status = Some("cancelled");
            view.run_dir = None;
            view.log_path = None;
            view.hint = "已取消，还没有开始运行。可以重新运行。".into();
            *slot = Some(Held::Finished(view));
        }
        // The waiting thread writes the real summary once the tree is gone.
        Some(Held::Running { view, cancel }) => {
            cancel.cancel();
            let mut view = view;
            view.hint = "正在取消，进程树结束后这里会显示摘要。".into();
            *slot = Some(Held::Running { view, cancel });
        }
        Some(finished) => *slot = Some(finished),
        None => {}
    }
}

/// Forgets a finished run so the next one starts clean. A run in progress is left alone.
pub fn discard() {
    let mut slot = held();
    if let Some(Held::Finished(view)) = slot.take() {
        remove_dir(view.run_dir.as_deref());
    } else if let Some(held) = slot.take() {
        *slot = Some(held);
    }
}

fn remove_dir(dir: Option<&Path>) {
    if let Some(dir) = dir {
        let _ = std::fs::remove_dir_all(dir);
    }
}

/// One finished run as the page shows it: how it ended, where, what the package validated to, and
/// a sentence for the ending. Never blank, whatever the status.
fn summary(
    started: &View,
    run_dir: &Path,
    log_path: &Path,
    ended: &agent_run::Ended,
    report: &Report,
) -> View {
    let item = report.items.first().cloned().unwrap_or(Value::Null);
    let status = item
        .get("status")
        .and_then(Value::as_str)
        .unwrap_or("failed");
    let manifest = item
        .get("manifestPath")
        .and_then(Value::as_str)
        .map(PathBuf::from);
    let validation = item.get("validation").cloned().filter(|value| !value.is_null());
    let checked = validation.as_ref().is_some_and(passed);
    let mut view = started.clone();
    view.phase = Phase::Finished;
    view.run_dir = Some(run_dir.to_owned());
    view.log_path = Some(log_path.to_owned());
    view.log_tail = super::log_tail(log_path, TAIL);
    view.status = Some(match status {
        "succeeded" => "succeeded",
        "cancelled" => "cancelled",
        "timeout" => "timeout",
        "no_manifest" => "no_manifest",
        "ambiguous_manifest" => "ambiguous_manifest",
        _ => "failed",
    });
    view.exit_code = ended.exit_code;
    view.duration_ms = Some(ended.duration.as_millis() as u64);
    view.manifest_path = manifest;
    view.can_import = checked && view.manifest_path.is_some();
    view.validation = validation;
    // A package that failed validation is not a success worth calling one: the ending is accurate
    // about the Agent, but the summary must not say 校验通过 beside the errors it reported.
    if view.status == Some("succeeded") && !checked {
        view.status = Some("rejected");
    }
    view.hint = hint(view.status.unwrap_or("failed"), &report.errors);
    // The launcher's own words for why nothing ran are the most useful error there is.
    view.error = match ended.error.as_ref() {
        Some(error) => Some(error.clone()),
        None => report
            .errors
            .first()
            .filter(|problem| problem.code == "agent_not_started")
            .map(|problem| problem.message.clone()),
    };
    view
}

/// A run the launcher could not even start: the command line that failed stays on screen, and the
/// player is told what to change. A refused run's directory is already gone, so its paths are
/// dropped rather than shown pointing nowhere.
fn unable_to_start(started: &View, error: &anyhow::Error) -> View {
    let mut view = started.clone();
    view.phase = Phase::Finished;
    view.status = Some("failed");
    view.error = Some(format!("{error:#}"));
    if error.is::<agent_run::Busy>() {
        view.run_dir = None;
        view.log_path = None;
        view.prompt_path = None;
        view.log_tail = Vec::new();
        view.hint = "另一个代跑正在进行，同一时刻只能运行一个。请等它结束或取消后再试。".into();
        return view;
    }
    view.log_tail = view
        .log_path
        .as_ref()
        .map(|log| super::log_tail(log, TAIL))
        .unwrap_or_default();
    view.hint =
        "Agent 没有启动。检查设置里的命令模板、程序路径和日志末尾的说明，再重试。".into();
    view
}

/// True when `cheats validate` judged the package importable as it stands.
fn passed(validation: &Value) -> bool {
    validation
        .get("errors")
        .and_then(Value::as_array)
        .is_some_and(|errors| errors.is_empty())
}

/// A sentence the player can act on, per ending.
fn hint(status: &str, errors: &[super::Problem]) -> String {
    if errors.iter().any(|problem| problem.code == "agent_not_started") {
        return "Agent 没有启动。检查设置里的命令模板和程序路径，再重试；复制提示词路径始终可用。"
            .into();
    }
    match status {
        "succeeded" => {
            "校验通过。可以带入导入预览，导入仍要你在面板里确认；复制提示词路径同样可用。".into()
        }
        "rejected" => {
            "资源包没有通过校验，不能导入。看校验结果里逐项的问题和日志末尾，修好后重新运行；复制提示词路径同样可用。"
                .into()
        }
        "cancelled" => "已取消，进程树已结束。可以重新运行，或复制提示词在终端里跑。".into(),
        "timeout" => {
            "运行超时，进程树已结束。日志末尾是它做到哪里；可以复制提示词在终端里跑完，或检查 Agent 是否卡在提问。"
                .into()
        }
        "no_manifest" => {
            "没有找到资源包。看日志末尾 Agent 说了什么，确认它按提示把 manifest.json 写进运行目录。"
                .into()
        }
        "ambiguous_manifest" => {
            "找到不止一个 manifest.json，无法确定用哪个。删掉多余的再运行，或复制提示词手动跑。"
                .into()
        }
        _ => "Agent 返回非零。日志末尾通常写着原因；可以修好命令模板后重试，复制提示词路径始终可用。"
            .into(),
    }
}

/// The command line as the launcher runs it: the program, then each argument quoted only when it
/// holds a space or is empty, as the split produces them.
/// The command line as the launcher runs it: the program, then each argument as one word, quoted
/// and escaped the way the Agent will see it. A word needs quoting when it is empty or holds a
/// space, a tab or a quote; quoting doubles the backslashes before a quote and before the closing
/// quote, so the preview reads back as exactly the arguments that started.
pub fn command_line(program: &str, args: &[String]) -> String {
    let quote = |word: &str| {
        if !word.is_empty() && !word.contains([' ', '\t', '"']) {
            return word.to_owned();
        }
        let mut quoted = String::with_capacity(word.len() + 2);
        quoted.push('"');
        let mut backslashes = 0;
        for c in word.chars() {
            match c {
                '\\' => {
                    backslashes += 1;
                    quoted.push('\\');
                }
                '"' => {
                    // Every backslash here must be doubled, and the quote escaped.
                    quoted.extend(std::iter::repeat_n('\\', backslashes + 1));
                    quoted.push('"');
                    backslashes = 0;
                }
                c => {
                    backslashes = 0;
                    quoted.push(c);
                }
            }
        }
        // A trailing run of backslashes would otherwise escape the closing quote.
        quoted.extend(std::iter::repeat_n('\\', backslashes));
        quoted.push('"');
        quoted
    };
    std::iter::once(quote(program))
        .chain(args.iter().map(|arg| quote(arg)))
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_command_line_quotes_only_the_words_that_need_it() {
        let args = [
            "exec".to_owned(),
            "C:\\My Tools\\prompt.md".to_owned(),
            String::new(),
        ];
        assert_eq!(
            command_line("C:\\Program Files\\agent.exe", &args),
            r#""C:\Program Files\agent.exe" exec "C:\My Tools\prompt.md" """#
        );
    }

    #[test]
    fn a_word_with_a_quote_is_shown_escaped_so_the_preview_reads_back_as_it_runs() {
        // A quote forces quoting, and each backslash before it is doubled.
        assert_eq!(
            command_line("agent", &[r#"a"b"#.to_owned()]),
            r#"agent "a\"b""#
        );
        // A trailing backslash must not escape the closing quote.
        assert_eq!(
            command_line(r#"C:\out dir\"#, &[r#"x y\"#.to_owned()]),
            r#""C:\out dir\\" "x y\\""#
        );
        // Ordinary words stay bare, so the preview is readable.
        assert_eq!(
            command_line("agent", &["--flag".to_owned(), "value".to_owned()]),
            "agent --flag value"
        );
    }

    #[test]
    fn an_idle_page_still_has_a_readable_view() {
        let view = idle();
        assert_eq!(view.phase, Phase::Idle);
        assert_eq!(view.template, RUNNABLE);
        assert_eq!(view.timeout_ms, 20 * 60 * 1000);
        assert!(view.command.is_empty());
        assert!(!view.can_import);
        assert!(view.log_tail.is_empty());
    }

    #[test]
    fn every_ending_gets_a_sentence_and_an_agent_that_never_started_says_so_first() {
        for status in [
            "succeeded",
            "rejected",
            "failed",
            "cancelled",
            "timeout",
            "no_manifest",
            "ambiguous_manifest",
            "unheard_of",
        ] {
            assert!(!hint(status, &[]).trim().is_empty(), "{status}");
        }
        let not_started = super::super::Problem {
            code: "agent_not_started",
            message: "无法启动 Agent".into(),
            item: Value::Null,
        };
        assert!(hint("failed", &[not_started]).contains("没有启动"));
    }

    #[test]
    fn a_package_is_offerable_only_when_validation_found_nothing_wrong() {
        assert!(passed(&serde_json::json!({ "items": [], "errors": [] })));
        assert!(!passed(
            &serde_json::json!({ "items": [], "errors": [{ "code": "rejected" }] })
        ));
        assert!(!passed(&serde_json::json!({})));
    }
}
