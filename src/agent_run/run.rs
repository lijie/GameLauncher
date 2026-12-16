//! One launcher-run Agent from start to end: its run directory, the run lock shared by every
//! entry point on this device, and the Job Object that holds the Agent's whole process tree.
//! Nothing here opens the library.
use super::{Invocation, PROMPT, invocation};
use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::ffi::OsString;
use std::fs::{self, File};
use std::io::{self, Write};
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant, SystemTime};
use std::{fmt, mem, ptr, thread};
use windows_sys::Win32::Foundation::{INVALID_HANDLE_VALUE, WAIT_OBJECT_0};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, TH32CS_SNAPTHREAD, THREADENTRY32, Thread32First, Thread32Next,
};
use windows_sys::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    JOBOBJECT_BASIC_ACCOUNTING_INFORMATION, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
    JobObjectBasicAccountingInformation, JobObjectExtendedLimitInformation,
    QueryInformationJobObject, SetInformationJobObject, TerminateJobObject,
};
use windows_sys::Win32::System::Threading::{
    CREATE_NO_WINDOW, CREATE_SUSPENDED, OpenThread, ResumeThread, THREAD_SUSPEND_RESUME,
    WaitForSingleObject,
};

/// How long an Agent may run unless the caller sets another limit.
pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(20 * 60);
/// The exit code a cancelled tree is ended with: what Ctrl+C leaves (`STATUS_CONTROL_C_EXIT`).
pub const CANCELLED_EXIT_CODE: i32 = 0xC000_013A_u32 as i32;
/// The exit code a tree that ran out of time is ended with (`ERROR_TIMEOUT`).
pub const TIMEOUT_EXIT_CODE: i32 = 1460;

const RUNS: &str = "agent-runs";
pub(super) const LOG: &str = "agent.log";
const LOCK: &str = "run.lock";
const ACTIVE: &str = "active.json";
const KEEP_RUNS: usize = 10;
const KEEP_FOR: Duration = Duration::from_secs(7 * 24 * 60 * 60);
const POLL: Duration = Duration::from_millis(50);
/// How long a terminated tree may take to leave the Job Object.
const SETTLE: Duration = Duration::from_secs(10);

/// What one run starts with.
pub struct RunRequest<'a> {
    pub data_dir: &'a Path,
    pub game: i64,
    /// The command template, split by `invocation`.
    pub command: &'a str,
    /// The filled prompt, written to the run directory's `prompt.md`.
    pub prompt: &'a str,
    pub timeout: Duration,
    /// Set for the Agent on top of the launcher's own environment.
    pub env: Vec<(OsString, OsString)>,
    /// True when the launcher runs the Agent unattended: the 「代跑模式」 section is appended to
    /// `prompt` and the run is given the library location and a `PATH` that reaches the launcher.
    pub headless: bool,
    /// A way to end this run from elsewhere, such as a Ctrl+C handler. The default never fires.
    pub cancel: Canceller,
}

/// How a run ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    /// The Agent exited with code 0.
    Succeeded,
    /// The Agent exited with another code, or could not be started.
    Failed,
    Cancelled,
    Timeout,
}

#[derive(Debug, Clone)]
pub struct Ended {
    pub status: Status,
    /// The Agent's exit code. Absent when it never started.
    pub exit_code: Option<i32>,
    pub duration: Duration,
    /// Why the Agent could not be started.
    pub error: Option<String>,
}

/// Another run holds the lock. Its holder is shown when `active.json` could be read.
#[derive(Debug)]
pub struct Busy {
    pub pid: Option<u32>,
    pub run_dir: Option<PathBuf>,
}

impl fmt::Display for Busy {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("另一个代跑正在进行")?;
        if let (Some(pid), Some(dir)) = (self.pid, &self.run_dir) {
            write!(f, "（进程 {pid}，运行目录 {}）", dir.display())?;
        }
        f.write_str("，同一时刻只能运行一个。请等它结束或取消后再试")
    }
}

impl std::error::Error for Busy {}

/// The process-wide canceller a Ctrl+C or Ctrl+Break handler flips.
static CTRL_CANCEL: std::sync::OnceLock<Canceller> = std::sync::OnceLock::new();

impl Canceller {
    /// Returns the one canceller for this process, creating it on first call, so a Ctrl+C handler
    /// registered with [`install_ctrl_c`] can be shared with the run that is waiting.
    pub fn shared() -> Self {
        CTRL_CANCEL.get_or_init(Self::default).clone()
    }
}

/// Makes Ctrl+C and Ctrl+Break cancel the run made with [`Canceller::shared`] instead of ending
/// the launcher immediately, so the run still gets its log line and its report. A second Ctrl+C
/// before the run is done is left to the default handler, which ends the launcher at once.
pub fn install_ctrl_c() {
    use windows_sys::Win32::System::Console::{CTRL_BREAK_EVENT, CTRL_C_EVENT};
    static ONCE: AtomicBool = AtomicBool::new(false);
    unsafe extern "system" fn handler(event: u32) -> i32 {
        if event != CTRL_C_EVENT && event != CTRL_BREAK_EVENT {
            return 0;
        }
        match CTRL_CANCEL.get() {
            Some(cancel) if !ONCE.swap(true, Ordering::SeqCst) => {
                cancel.cancel();
                1
            }
            _ => 0,
        }
    }
    // SAFETY: the handler is a plain `extern "system"` function that only flips atomic flags.
    unsafe { windows_sys::Win32::System::Console::SetConsoleCtrlHandler(Some(handler), 1) };
}

/// Who holds the run lock, for the message another entry point shows.
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Active {
    pid: u32,
    run_dir: PathBuf,
}

/// Asks a run to end its process tree. Cloned freely, for example into a Ctrl+C handler.
#[derive(Debug, Clone, Default)]
pub struct Canceller(Arc<AtomicBool>);

impl Canceller {
    pub fn cancel(&self) {
        self.0.store(true, Ordering::SeqCst);
    }

    fn cancelled(&self) -> bool {
        self.0.load(Ordering::SeqCst)
    }
}

/// A started run. Holds the run lock until `wait` returns or the run is dropped; dropping it
/// without waiting ends the process tree.
pub struct Run {
    dir: PathBuf,
    log: File,
    // Declared before `lock` so the tree is ended before the lock is released.
    process: std::result::Result<Tree, String>,
    started: Instant,
    timeout: Duration,
    cancel: Canceller,
    _lock: Lock,
}

/// The Agent's first process and the Job Object holding it and everything it starts.
/// Closing the job ends the tree, so a launcher that dies takes its Agent with it.
struct Tree {
    child: Child,
    job: OwnedHandle,
}

/// The run lock. The OS releases it when the holder exits, however it exits, so a lock left
/// by a crashed launcher is taken over by the next run.
struct Lock {
    _file: File,
    active: PathBuf,
}

impl Drop for Lock {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.active);
    }
}

/// A run made ready but not started: its own directory, the `prompt.md` the Agent is given, and
/// exactly the command that would be started. Preparing takes no lock, so a page may show the same
/// command line for as long as the player likes; the lock is taken when the run starts.
pub struct Prepared {
    runs: PathBuf,
    dir: PathBuf,
    log: File,
    invocation: Invocation,
    env: Vec<(OsString, OsString)>,
    timeout: Duration,
    cancel: Canceller,
}

impl Prepared {
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    pub fn log_path(&self) -> PathBuf {
        self.dir.join(LOG)
    }

    pub fn invocation(&self) -> &Invocation {
        &self.invocation
    }
}

/// Creates one run's directory, writes `prompt.md` and works out the command without starting
/// anything or taking the run lock. A preparation that fails removes the directory it made.
pub fn prepare(request: RunRequest) -> Result<Prepared> {
    let runs = request.data_dir.join(RUNS);
    fs::create_dir_all(&runs)?;
    let dir = create_run_dir(&runs, request.game)?;
    prune(&runs, &dir, SystemTime::now());
    let ready = (|dir: &Path| -> Result<Prepared> {
        let log = File::options()
            .append(true)
            .create(true)
            .open(dir.join(LOG))?;
        let mut env = request.env;
        // A headless run is told where the package goes and given the environment that makes the
        // section's promises true; both come from one plan, made once the directory exists.
        if request.headless {
            let plan = super::plan(
                request.prompt,
                &super::RunContext {
                    run_dir: dir,
                    data_dir: request.data_dir,
                    launcher_dir: &super::launcher_dir()?,
                },
                std::env::var_os("PATH").as_deref(),
            )?;
            env.extend(plan.env);
            fs::write(dir.join(PROMPT), &plan.prompt)?;
        } else {
            fs::write(dir.join(PROMPT), request.prompt)?;
        }
        let invocation = invocation(request.command, dir)?;
        Ok(Prepared {
            runs: runs.clone(),
            dir: dir.to_owned(),
            log,
            invocation,
            env,
            timeout: request.timeout,
            cancel: request.cancel,
        })
    })(&dir);
    if ready.is_err() {
        let _ = fs::remove_dir_all(&dir);
    }
    ready
}

/// Takes the run lock and starts the prepared Agent with its output going to `agent.log`. Fails
/// with `Busy` while another run holds the lock, and removes the prepared directory first: a run
/// that never started should leave nothing behind for `prune` to count. Once started, every
/// failure, including an Agent that cannot be started, is reported by `wait` and written to the log.
pub fn spawn_prepared(mut prepared: Prepared) -> Result<Run> {
    let lock = match acquire(&prepared.runs) {
        Ok(lock) => lock,
        // A refused start never ran, so its directory would only be litter.
        Err(error) => {
            let _ = fs::remove_dir_all(&prepared.dir);
            return Err(error);
        }
    };
    let _ = fs::write(
        &lock.active,
        serde_json::to_vec(&Active {
            pid: std::process::id(),
            run_dir: prepared.dir.clone(),
        })?,
    );
    note(&mut prepared.log, &describe(&prepared.invocation));
    let started = spawn(
        &prepared.invocation,
        &prepared.dir,
        &prepared.log,
        &prepared.env,
    );
    let process = started.map_err(|error| {
        let message = format!("无法启动 Agent：{error:#}");
        note(&mut prepared.log, &message);
        log::warn!(target: "agent", "{message} run={}", prepared.dir.display());
        message
    });
    log::info!(target: "agent", "代跑开始 run={}", prepared.dir.display());
    let Prepared {
        dir,
        log,
        timeout,
        cancel,
        ..
    } = prepared;
    Ok(Run {
        dir,
        log,
        process,
        started: Instant::now(),
        timeout,
        cancel,
        _lock: lock,
    })
}

/// Prepares and starts one run at once. Fails with `Busy` while another run holds the lock.
pub fn start(request: RunRequest) -> Result<Run> {
    spawn_prepared(prepare(request)?)
}

impl Run {
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    pub fn log_path(&self) -> PathBuf {
        self.dir.join(LOG)
    }

    pub fn canceller(&self) -> Canceller {
        self.cancel.clone()
    }

    /// Blocks until the Agent exits, is cancelled or runs out of time. Whatever the ending, no
    /// process of the tree is left when this returns, and the run lock is then released.
    pub fn wait(mut self) -> Ended {
        let tree = match mem::replace(&mut self.process, Err(String::new())) {
            Ok(tree) => tree,
            Err(error) => {
                return self.finish(Status::Failed, None, Some(error));
            }
        };
        let Tree { mut child, job } = tree;
        let status = loop {
            if exited(&child, POLL) {
                break None;
            }
            if self.cancel.cancelled() {
                break Some((Status::Cancelled, CANCELLED_EXIT_CODE));
            }
            if self.started.elapsed() >= self.timeout {
                break Some((Status::Timeout, TIMEOUT_EXIT_CODE));
            }
        };
        if let Some((_, code)) = status {
            terminate(&job, code as u32);
        }
        // Waiting is bounded: should the job outlive the terminate call, the Agent is killed.
        let deadline = Instant::now() + SETTLE;
        while !exited(&child, POLL) && Instant::now() < deadline {}
        if !exited(&child, Duration::ZERO) {
            let _ = child.kill();
        }
        let exit_code = child.wait().ok().and_then(|status| status.code());
        // An Agent that exited may have left processes behind; they belong to the run too.
        let left = active_processes(&job);
        if left > 0 {
            note(
                &mut self.log,
                &format!("Agent 已退出，结束其留下的 {left} 个进程"),
            );
            terminate(&job, 1);
        }
        settle(&job);
        let status = match status {
            Some((status, _)) => status,
            None if exit_code == Some(0) => Status::Succeeded,
            None => Status::Failed,
        };
        self.finish(status, exit_code, None)
    }

    fn finish(mut self, status: Status, exit_code: Option<i32>, error: Option<String>) -> Ended {
        let duration = self.started.elapsed();
        let what = match status {
            Status::Succeeded => "运行成功",
            Status::Failed => "运行失败",
            Status::Cancelled => "已取消，进程树已结束",
            Status::Timeout => "运行超时，进程树已结束",
        };
        let code = exit_code.map_or("无".into(), |code| code.to_string());
        note(
            &mut self.log,
            &format!(
                "{what}，返回码 {code}，用时 {:.1} 秒",
                duration.as_secs_f64()
            ),
        );
        log::info!(
            target: "agent",
            "代跑结束 status={status:?} exit_code={code} duration_ms={} run={}",
            duration.as_millis(),
            self.dir.display()
        );
        Ended {
            status,
            exit_code,
            duration,
            error,
        }
    }
}

/// Appends a launcher line to `agent.log`, set apart from the Agent's own output.
fn note(log: &mut File, line: &str) {
    let _ = writeln!(log, "[启动器] {line}");
}

fn describe(invocation: &Invocation) -> String {
    let mut line = format!("运行 {:?}", invocation.program);
    for arg in &invocation.args {
        line.push_str(&format!(" {arg:?}"));
    }
    let program = Path::new(&invocation.program);
    let batch = program
        .extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| ["cmd", "bat"].contains(&extension.to_ascii_lowercase().as_str()));
    if batch {
        // Rust quotes every argument and escapes `%` for cmd.exe, so nothing is expanded.
        line.push_str("，批处理文件经 cmd.exe 运行，参数按原文传入");
    }
    if invocation.via_stdin {
        line.push_str("，提示词经标准输入传入");
    }
    line
}

fn acquire(runs: &Path) -> Result<Lock> {
    let file = File::options()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(runs.join(LOCK))?;
    let active = runs.join(ACTIVE);
    match file.try_lock() {
        Ok(()) => Ok(Lock {
            _file: file,
            active,
        }),
        Err(fs::TryLockError::WouldBlock) => {
            let holder = fs::read(&active)
                .ok()
                .and_then(|bytes| serde_json::from_slice::<Active>(&bytes).ok());
            Err(Busy {
                pid: holder.as_ref().map(|holder| holder.pid),
                run_dir: holder.map(|holder| holder.run_dir),
            }
            .into())
        }
        Err(fs::TryLockError::Error(error)) => Err(error.into()),
    }
}

/// `<local time>-<game id>`, with `-2`, `-3`… when a run already took that second.
fn create_run_dir(runs: &Path, game: i64) -> io::Result<PathBuf> {
    // SAFETY: GetLocalTime has no preconditions.
    let t = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
    let base = format!(
        "{:04}{:02}{:02}-{:02}{:02}{:02}-{game}",
        t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond
    );
    let mut name = base.clone();
    for n in 2.. {
        let dir = runs.join(&name);
        match fs::create_dir(&dir) {
            Ok(()) => return std::path::absolute(dir),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                name = format!("{base}-{n}");
            }
            Err(error) => return Err(error),
        }
    }
    unreachable!()
}

/// Whether `name` is a run directory's name, so nothing else under `agent-runs` is removed.
fn is_run_name(name: &str) -> bool {
    let digits = |part: &str, len: Option<usize>| {
        !part.is_empty()
            && len.is_none_or(|len| part.len() == len)
            && part.bytes().all(|b| b.is_ascii_digit())
    };
    let parts: Vec<&str> = name.split('-').collect();
    matches!(parts.len(), 3 | 4)
        && digits(parts[0], Some(8))
        && digits(parts[1], Some(6))
        && parts[2..].iter().all(|part| digits(part, None))
}

/// Removes run directories beyond the newest ten or created more than seven days before `now`.
/// `current` is never removed. A directory that cannot be removed is left for next time.
fn prune(runs: &Path, current: &Path, now: SystemTime) {
    let Ok(entries) = fs::read_dir(runs) else {
        return;
    };
    let mut found: Vec<(SystemTime, PathBuf)> = entries
        .flatten()
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
        .filter(|entry| entry.file_name().to_str().is_some_and(is_run_name))
        .filter_map(|entry| Some((entry.metadata().ok()?.created().ok()?, entry.path())))
        .collect();
    found.sort_by(|a, b| b.cmp(a));
    for (index, (created, dir)) in found.into_iter().enumerate() {
        let old = now.duration_since(created).is_ok_and(|age| age > KEEP_FOR);
        if dir == current || (index < KEEP_RUNS && !old) {
            continue;
        }
        match fs::remove_dir_all(&dir) {
            Ok(()) => log::info!(target: "agent", "清理旧运行目录 run={}", dir.display()),
            Err(error) => {
                log::warn!(target: "agent", "旧运行目录无法清理 run={} error={error}", dir.display())
            }
        }
    }
}

fn spawn(
    invocation: &Invocation,
    dir: &Path,
    log: &File,
    env: &[(OsString, OsString)],
) -> io::Result<Tree> {
    let job = new_job()?;
    let stdin = if invocation.via_stdin {
        Stdio::from(File::open(&invocation.prompt_path)?)
    } else {
        Stdio::null()
    };
    let mut command = Command::new(&invocation.program);
    command
        .args(&invocation.args)
        .current_dir(dir)
        .stdin(stdin)
        .stdout(log.try_clone()?)
        .stderr(log.try_clone()?)
        .envs(env.iter().map(|(key, value)| (key, value)))
        // Suspended until it is in the job, so nothing it starts can escape.
        .creation_flags(CREATE_NO_WINDOW | CREATE_SUSPENDED);
    let mut child = command.spawn()?;
    // SAFETY: Both handles are valid for the duration of the call.
    let assigned =
        unsafe { AssignProcessToJobObject(job.as_raw_handle(), child.as_raw_handle()) != 0 };
    let started = if assigned {
        resume(child.id())
    } else {
        Err(io::Error::last_os_error())
    };
    if let Err(error) = started {
        let _ = child.kill();
        let _ = child.wait();
        return Err(error);
    }
    Ok(Tree { child, job })
}

fn new_job() -> io::Result<OwnedHandle> {
    // SAFETY: Null attributes and name create an unnamed job; a non-null result is owned below.
    let handle = unsafe { CreateJobObjectW(ptr::null(), ptr::null()) };
    if handle.is_null() {
        return Err(io::Error::last_os_error());
    }
    let job = unsafe { OwnedHandle::from_raw_handle(handle) };
    let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
    limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
    // SAFETY: The struct lives through the call and its size is passed.
    let set = unsafe {
        SetInformationJobObject(
            job.as_raw_handle(),
            JobObjectExtendedLimitInformation,
            (&raw const limits).cast(),
            mem::size_of_val(&limits) as u32,
        )
    };
    if set == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(job)
}

/// Resumes the only thread of a process created suspended.
fn resume(pid: u32) -> io::Result<()> {
    // SAFETY: A snapshot handle is owned below; the entry struct outlives each call.
    let snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0) };
    if snapshot == INVALID_HANDLE_VALUE {
        return Err(io::Error::last_os_error());
    }
    let snapshot = unsafe { OwnedHandle::from_raw_handle(snapshot) };
    let mut entry = THREADENTRY32 {
        dwSize: mem::size_of::<THREADENTRY32>() as u32,
        ..Default::default()
    };
    let mut resumed = false;
    let mut more = unsafe { Thread32First(snapshot.as_raw_handle(), &mut entry) } != 0;
    while more {
        if entry.th32OwnerProcessID == pid {
            let thread = unsafe { OpenThread(THREAD_SUSPEND_RESUME, 0, entry.th32ThreadID) };
            if thread.is_null() {
                return Err(io::Error::last_os_error());
            }
            let thread = unsafe { OwnedHandle::from_raw_handle(thread) };
            if unsafe { ResumeThread(thread.as_raw_handle()) } == u32::MAX {
                return Err(io::Error::last_os_error());
            }
            resumed = true;
        }
        more = unsafe { Thread32Next(snapshot.as_raw_handle(), &mut entry) } != 0;
    }
    if resumed {
        Ok(())
    } else {
        Err(io::Error::other("找不到 Agent 进程的主线程"))
    }
}

fn exited(child: &Child, wait: Duration) -> bool {
    // SAFETY: The child handle stays open while `child` lives.
    unsafe { WaitForSingleObject(child.as_raw_handle(), wait.as_millis() as u32) == WAIT_OBJECT_0 }
}

fn terminate(job: &OwnedHandle, code: u32) {
    // SAFETY: The job handle is valid.
    if unsafe { TerminateJobObject(job.as_raw_handle(), code) } == 0 {
        log::warn!(target: "agent", "无法结束进程树 error={}", io::Error::last_os_error());
    }
}

fn active_processes(job: &OwnedHandle) -> u32 {
    let mut info = JOBOBJECT_BASIC_ACCOUNTING_INFORMATION::default();
    // SAFETY: The struct lives through the call and its size is passed.
    let ok = unsafe {
        QueryInformationJobObject(
            job.as_raw_handle(),
            JobObjectBasicAccountingInformation,
            (&raw mut info).cast(),
            mem::size_of_val(&info) as u32,
            ptr::null_mut(),
        )
    };
    if ok == 0 { 0 } else { info.ActiveProcesses }
}

/// Waits until every process of a terminated tree has left the job.
fn settle(job: &OwnedHandle) {
    let deadline = Instant::now() + SETTLE;
    while active_processes(job) > 0 && Instant::now() < deadline {
        thread::sleep(Duration::from_millis(10));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DAY: Duration = Duration::from_secs(24 * 60 * 60);

    /// Creates run directories oldest first, so creation order and name order agree.
    fn runs(count: usize) -> (tempfile::TempDir, Vec<PathBuf>) {
        let root = tempfile::tempdir().unwrap();
        let dirs = (0..count)
            .map(|n| {
                let dir = root.path().join(format!("20261216-1200{n:02}-12"));
                fs::create_dir(&dir).unwrap();
                fs::write(dir.join(LOG), "log").unwrap();
                dir
            })
            .collect();
        (root, dirs)
    }

    fn left(root: &Path) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(root)
            .unwrap()
            .flatten()
            .map(|entry| entry.file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }

    fn names(dirs: &[PathBuf]) -> Vec<String> {
        dirs.iter()
            .map(|dir| dir.file_name().unwrap().to_str().unwrap().to_owned())
            .collect()
    }

    #[test]
    fn runs_within_ten_and_seven_days_are_all_kept() {
        let (root, dirs) = runs(10);
        prune(root.path(), &dirs[9], SystemTime::now() + 6 * DAY);
        assert_eq!(left(root.path()), names(&dirs));
    }

    #[test]
    fn only_the_newest_ten_runs_are_kept() {
        let (root, dirs) = runs(13);
        prune(root.path(), &dirs[12], SystemTime::now());
        assert_eq!(left(root.path()), names(&dirs[3..]));
    }

    #[test]
    fn runs_older_than_seven_days_are_removed_but_never_the_current_one() {
        let (root, dirs) = runs(4);
        prune(root.path(), &dirs[3], SystemTime::now() + 8 * DAY);
        assert_eq!(left(root.path()), names(&dirs[3..]));
    }

    #[test]
    fn nothing_but_run_directories_is_touched() {
        let (root, dirs) = runs(1);
        for other in [
            "notes",
            "20261216-1200-12",
            "20261216-120000-x",
            "2026121-120000-1-2-3",
        ] {
            fs::create_dir(root.path().join(other)).unwrap();
        }
        fs::write(root.path().join(LOCK), "").unwrap();
        fs::write(root.path().join("20261216-120001-12"), "a file").unwrap();
        let current = root.path().join("20261216-120059-12-2");
        fs::create_dir(&current).unwrap();
        let before = left(root.path());
        prune(root.path(), &current, SystemTime::now() + 30 * DAY);
        let after = left(root.path());
        assert!(!after.contains(&names(&dirs)[0]));
        let mut expected = before;
        expected.retain(|name| name != &names(&dirs)[0]);
        assert_eq!(after, expected);
    }
}
