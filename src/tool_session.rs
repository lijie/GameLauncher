//! External tools inside a play session. The session worker opens them at their
//! timing, records each request, asks only the processes it started to close
//! normally, and keeps their runtime copies until they exit.
use crate::Library;
use crate::tools::{RunEnd, RunOutcome, RunningTool, Timing, ToolLaunch, system_clues};
use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::time::{Duration, Instant};

/// How long a tool may take to answer a close request before it counts as kept open.
const CLOSE_GRACE: Duration = Duration::from_secs(5);
const WHILE_RUNNING_NOTICE: &str = "游戏运行中打开，此时可能无法安全备份，本次没有使用前恢复点";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolRequest {
    pub resource: String,
    pub version: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ToolState {
    /// Windows started a process. Whether the table loaded is not known.
    Opened,
    Failed,
    /// Opens after a delay unless the game exits first.
    Scheduled,
    /// Manual only: open it separately while the game runs.
    Manual,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct ToolStatus {
    pub resource: String,
    pub version: String,
    pub name: String,
    pub timing: Timing,
    pub state: ToolState,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pid: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
}

impl ToolStatus {
    pub(crate) fn new(launch: &ToolLaunch, state: ToolState) -> Self {
        Self {
            resource: launch.resource.clone(),
            version: launch.version.clone(),
            name: launch.name.clone(),
            timing: launch.timing,
            state,
            pid: None,
            message: None,
        }
    }
}

/// Check trust, entry and CE and build a fresh copy. Nothing is started.
pub(crate) fn prepare(library: &Library, request: &ToolRequest) -> Result<ToolLaunch> {
    library.prepare_tool(&request.resource, &request.version, &system_clues())
}

/// A tool this session started. Only these are ever asked to close.
pub(crate) struct Owned {
    tool: RunningTool,
    /// None if the request could not be recorded. The tool is still owned.
    run: Option<i64>,
}

impl Owned {
    pub(crate) fn link(&self, library: &Library, session: i64) -> Result<()> {
        self.run.map_or(Ok(()), |run| library.link_tool_run(run, session))
    }

    pub(crate) fn exited(&self, timeout: Duration) -> bool {
        matches!(self.tool.process.wait(timeout), Ok(Some(_)) | Err(_))
    }
}

/// Open a prepared tool and record the request. A failure is reported, never retried.
pub(crate) fn open(
    library: &Library,
    game: i64,
    session: Option<i64>,
    launch: ToolLaunch,
    while_running: bool,
) -> (ToolStatus, Option<Owned>) {
    let mut status = ToolStatus::new(&launch, ToolState::Opened);
    let identity = launch.identity();
    let notice = while_running.then_some(WHILE_RUNNING_NOTICE);
    let (outcome, message, tool) = match library.start_tool(launch) {
        Ok(tool) => {
            status.pid = Some(tool.process.pid);
            (RunOutcome::Opened, notice.map(str::to_owned), Some(tool))
        }
        Err(error) => {
            status.state = ToolState::Failed;
            (RunOutcome::Failed, Some(format!("{error:#}")), None)
        }
    };
    let run = library.record_tool_run(game, session, &identity, while_running, outcome, message.as_deref());
    status.message = match &run {
        Err(error) => Some(match message {
            Some(message) => format!("{message}；未能记录本次请求：{error:#}"),
            None => format!("未能记录本次请求：{error:#}"),
        }),
        Ok(_) => message,
    };
    (status, tool.map(|tool| Owned { tool, run: run.ok() }))
}

/// A delayed tool whose game exited first is never opened.
pub(crate) fn cancel(library: &Library, game: i64, session: i64, launch: ToolLaunch) -> Result<()> {
    library.record_tool_run(game, Some(session), &launch.identity(), false, RunOutcome::Cancelled, Some("游戏已先退出，已取消延迟打开"))?;
    launch.discard()
}

/// Tools that were asked to close and are now waited on.
pub(crate) struct Closing(Vec<(Owned, Asked)>);

enum Asked {
    AlreadyExited,
    Posted,
    /// No window yet. A tool that is still starting gets a few more tries.
    NoWindow,
}

/// Ask every tool this session started to close normally. Tools that already
/// exited are noted; nothing is terminated.
pub(crate) fn request_close(tools: Vec<Owned>) -> Closing {
    Closing(
        tools
            .into_iter()
            .map(|owned| {
                let asked = if owned.exited(Duration::ZERO) {
                    Asked::AlreadyExited
                } else if owned.tool.process.request_close() > 0 {
                    Asked::Posted
                } else {
                    Asked::NoWindow
                };
                (owned, asked)
            })
            .collect(),
    )
}

impl Closing {
    /// Record how each tool ended, then keep each copy until its tool exits.
    pub(crate) fn settle(self, library: Option<&Library>) {
        let mut remaining = Vec::new();
        for (owned, asked) in self.0 {
            let deadline = Instant::now() + CLOSE_GRACE;
            let left = || deadline.saturating_duration_since(Instant::now());
            let end = match asked {
                Asked::AlreadyExited => RunEnd::ExitedFirst,
                Asked::Posted if owned.exited(left()) => RunEnd::Closed,
                Asked::Posted => RunEnd::KeptOpen,
                Asked::NoWindow => loop {
                    if owned.exited(Duration::from_millis(200)) {
                        break RunEnd::ExitedFirst;
                    }
                    if owned.tool.process.request_close() > 0 {
                        break if owned.exited(left()) { RunEnd::Closed } else { RunEnd::KeptOpen };
                    }
                    if left().is_zero() {
                        break RunEnd::NotClosable;
                    }
                },
            };
            if let (Some(library), Some(run)) = (library, owned.run) {
                let _ = library.end_tool_run(run, end);
            }
            remaining.push(owned);
        }
        hold(remaining);
    }
}

/// Block until every tool exits, then drop it, which removes its runtime copy.
pub(crate) fn hold(tools: Vec<Owned>) {
    for tool in tools {
        while !tool.exited(Duration::from_secs(1)) {}
    }
}
