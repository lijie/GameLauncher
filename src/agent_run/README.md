# src/agent_run

## Overview
Headless Agent execution runner for Windows: appends read-only run-mode instructions and injects `GAME_LAUNCHER_DATA_DIR`/`PATH`, manages timestamped run directories with retention pruning, enforces single-run locking via `run.lock`, runs child processes inside a kill-on-close Job Object, and locates the produced `manifest.json`.

## Interface
- Headless planning & manifest discovery (`headless.rs`):
  - `pub const MANIFEST: &str = "manifest.json"` `[headless.rs:MANIFEST]`
  - `pub struct RunContext<'a> { pub run_dir, pub data_dir, pub launcher_dir }` / `pub struct RunPlan { pub prompt, pub env }` `[headless.rs:RunContext]`, `[headless.rs:RunPlan]`
  - `pub fn plan(filled: &str, context: &RunContext, inherited_path: Option<&OsStr>) -> Result<RunPlan>` `[headless.rs:plan]`
  - `pub fn launcher_dir() -> std::io::Result<PathBuf>` `[headless.rs:launcher_dir]`
  - `pub enum Located { Found(PathBuf), NoManifest { expected, seen }, Unreadable { expected, reason }, Ambiguous { expected, candidates } }` / `pub fn locate_manifest(run_dir: &Path) -> Located` `[headless.rs:Located]`, `[headless.rs:locate_manifest]`
- Process runner (`run.rs`):
  - `pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(20 * 60)` `[run.rs:DEFAULT_TIMEOUT]`
  - `pub const CANCELLED_EXIT_CODE: i32 = 0xC000_013A_u32 as i32` / `pub const TIMEOUT_EXIT_CODE: i32 = 1460` `[run.rs:CANCELLED_EXIT_CODE]`, `[run.rs:TIMEOUT_EXIT_CODE]`
  - `pub(super) const LOG: &str = "agent.log"` `[run.rs:LOG]`
  - `pub struct RunRequest<'a>`, `pub enum Status { Succeeded, Failed, Cancelled, Timeout }`, `pub struct Ended`, `pub struct Busy` `[run.rs:RunRequest]`, `[run.rs:Status]`, `[run.rs:Ended]`, `[run.rs:Busy]`
  - `pub struct Canceller` (`shared()`, `cancel()`), `pub fn install_ctrl_c()` `[run.rs:Canceller]`, `[run.rs:install_ctrl_c]`
  - `pub struct Prepared` (`dir()`, `log_path()`, `invocation()`), `pub struct Run` (`dir()`, `log_path()`, `canceller()`, `wait()`), `pub fn prepare`, `pub fn spawn_prepared`, `pub fn start` `[run.rs:Prepared]`, `[run.rs:Run]`, `[run.rs:prepare]`, `[run.rs:spawn_prepared]`, `[run.rs:start]`

## Invariants
- `plan()` converts `run_dir`, `data_dir`, and `launcher_dir` to absolute paths before formatting prompt and env, preserves `filled` byte-for-byte, and prepends `launcher_dir` to `PATH` via `split_paths`/`join_paths` `[headless.rs:plan]`.
- The appended `「代跑模式」` prompt instructs the Agent to stay read-only against the library (only `cheats list`, `info`, `missing`, `outdated`, `validate`, `prompts`), write only one `manifest.json` inside `run_dir`, avoid auto-downloading, and output only the absolute manifest path on the last line `[headless.rs:section]`.
- `locate_manifest()` checks `run_dir/manifest.json` first using `fs::symlink_metadata` with `FILE_ATTRIBUTE_REPARSE_POINT == 0` so links/reparse points are not followed; otherwise it scans subdirectories to `SEARCH_DEPTH = 2` without following links (`entry.file_type().is_file()`), excludes `prompt.md`/`agent.log` at depth 0, returns `Unreadable` only if reading the top-level `run_dir` fails (unreadable subdirectories are silently skipped), and returns `Ambiguous` when multiple matches exist `[headless.rs:locate_manifest]`, `[headless.rs:scan]`.
- Retention constants: `KEEP_RUNS = 10`, `KEEP_FOR = 7 days`, `POLL = 50ms`, `SETTLE = 10s`; `prune()` never deletes `current` and matches only `<YYYYMMDD>-<HHMMSS>-<game>[-<n>]` directory names `[run.rs:KEEP_RUNS]`, `[run.rs:KEEP_FOR]`, `[run.rs:is_run_name]`, `[run.rs:prune]`.
- `Run` drops `process` before `_lock` so the Job Object closes and terminates child trees before releasing `run.lock` `[run.rs:Run]`.
- `prepare()` runs `prune()` before `plan`/`invocation` and cleans up the created run dir on error; `spawn_prepared()` deletes `prepared.dir` on any `acquire()` error and returns `Busy` on `WouldBlock` when acquiring `run.lock` `[run.rs:prepare]`, `[run.rs:prune]`, `[run.rs:spawn_prepared]`.
- Child processes are spawned with `CREATE_NO_WINDOW | CREATE_SUSPENDED`, assigned to a `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE` Job Object, and only then resumed via thread snapshot; failures kill and wait the child `[run.rs:new_job]`, `[run.rs:spawn]`, `[run.rs:resume]`.
- `Run::wait()` checks `exited(&child, POLL)` before cancel/timeout, passes `CANCELLED_EXIT_CODE` / `TIMEOUT_EXIT_CODE` to `terminate()`, waits up to `SETTLE` (10 s) before calling `child.kill()`, reports the actual `exit_code` from `child.wait()`, terminates orphan processes left in the job, and runs `settle()` (up to a second `SETTLE` wait of 10 s) `[run.rs:Run::wait]`, `[run.rs:settle]`.
- `install_ctrl_c()` intercepts only the first `CTRL_C_EVENT` or `CTRL_BREAK_EVENT` when `CTRL_CANCEL` is initialized `[run.rs:install_ctrl_c]`.

## Side Effects
- Creates, writes (`prompt.md`, `agent.log`, `active.json`), locks (`run.lock`), and prunes (`fs::remove_dir_all`) directories under `<data_dir>/agent-runs` `[run.rs:prepare]`, `[run.rs:prune]`, `[run.rs:spawn_prepared]`, `[run.rs:Lock]`.
- Registers a Win32 console handler via `SetConsoleCtrlHandler` `[run.rs:install_ctrl_c]`.
- Calls Win32 Job Object and process/thread APIs (`CreateJobObjectW`, `SetInformationJobObject`, `AssignProcessToJobObject`, `CreateToolhelp32Snapshot`, `OpenThread`, `ResumeThread`, `WaitForSingleObject`, `TerminateJobObject`, `QueryInformationJobObject`, `GetLocalTime`) `[run.rs:new_job]`, `[run.rs:spawn]`, `[run.rs:resume]`, `[run.rs:Run::wait]`.
- Emits logs to target `"agent"` and appends `[启动器]` status lines to `agent.log` `[run.rs:prepare]`, `[run.rs:Run::wait]`, `[run.rs:note]`.
- Read-only filesystem scanning in `locate_manifest` and `current_exe()` lookup in `launcher_dir` `[headless.rs:locate_manifest]`, `[headless.rs:launcher_dir]`.

## Verification
- Run: `cargo test --locked --workspace`
