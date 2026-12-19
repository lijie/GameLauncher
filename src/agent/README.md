# src/agent

## Overview
Process-local session controller managing at most one desktop-initiated Agent run at a time: filling the prompt, preparing the run directory, spawning the Agent on a background thread, polling log tails, cancelling, discarding, and summarizing validation results.

## Interface
- `pub const TAIL: usize = 20` `[session.rs:TAIL]`
- `pub enum Phase { Idle, Prepared, Running, Finished }` (`#[serde(rename_all = "snake_case")]`) `[session.rs:Phase]`
- `pub struct View` (`#[serde(rename_all = "camelCase")]`: `phase`, `game`, `template`, `command`, `via_stdin`, `prompt_path`, `run_dir`, `log_path`, `timeout_ms`, `log_tail`, `status`, `exit_code`, `duration_ms`, `manifest_path`, `validation`, `can_import`, `hint`, `notice`, `error`) `[session.rs:View]`
- `pub fn timeout() -> Duration` — returns `agent_run::DEFAULT_TIMEOUT` `[session.rs:timeout]`
- `pub fn view() -> View` `[session.rs:view]`
- `pub fn prepare(data_dir: &Path, game: i64) -> View` / `pub fn prepare_within(data_dir: &Path, game: i64, limit: Duration) -> View` `[session.rs:prepare]`, `[session.rs:prepare_within]`
- `pub fn start() -> View` `[session.rs:start]`
- `pub fn cancel()` `[session.rs:cancel]`
- `pub fn discard()` `[session.rs:discard]`
- `pub fn command_line(program: &str, args: &[String]) -> String` `[session.rs:command_line]`

## Invariants
- Global state `SESSION: Mutex<Option<Held>>` holds at most one `Ready`, `Running`, or `Finished` run; poisoned locks recover via `PoisonError::into_inner` `[session.rs:SESSION]`, `[session.rs:held]`.
- `view()` clones `View` and releases `SESSION` before calling `super::log_tail(&log, TAIL)` `[session.rs:view]`.
- `prepare_within()` leaves an active `Held::Running` session untouched; holds `SESSION` across `super::fill_run` and drops the lock before calling `agent_run::load_template` and `agent_run::prepare` with `headless: true` and empty `env`; sets `notice` only when `template.example` is true `[session.rs:prepare_within]`.
- `start()` transitions only `Held::Ready` -> `Held::Running` (clearing `notice`) and drops `SESSION` before spawning the worker thread `[session.rs:start]`.
- `cancel()` turns `Held::Ready` into `Held::Finished` (`status: "cancelled"`, clears `run_dir`/`log_path`, leaves `prompt_path` set), signals `cancel.cancel()` on `Held::Running` while keeping `Phase::Running`, and leaves `Finished`/`None` unchanged `[session.rs:cancel]`.
- `discard()` clears `SESSION` only when it is `Held::Finished` `[session.rs:discard]`.
- `summary()` limits `status` to `"succeeded"`, `"cancelled"`, `"timeout"`, `"no_manifest"`, `"ambiguous_manifest"`, `"rejected"`, or `"failed"`; `can_import` is true only when `validation.errors` is an empty array and `manifest_path` is `Some`; `"succeeded"` is rewritten to `"rejected"` only when `!checked` `[session.rs:summary]`, `[session.rs:passed]`.
- `unable_to_start()` clears `run_dir`, `log_path`, and `prompt_path` when the error is `agent_run::Busy` `[session.rs:unable_to_start]`.
- `command_line()` quotes arguments only when empty or containing `' '`, `'\t'`, or `'"'`, doubling backslashes before quotes and trailing backslashes `[session.rs:command_line]`.

## Side Effects
- Mutates process-global `SESSION` mutex across `prepare_within`, `start`, `cancel`, `discard`, and the background worker thread `[session.rs:SESSION]`, `[session.rs:start]`.
- Deletes run directories via `fs::remove_dir_all` (ignoring errors) when replacing non-running runs, cancelling a `Ready` run, or discarding a `Finished` run `[session.rs:remove_dir]`, `[session.rs:prepare_within]`, `[session.rs:cancel]`, `[session.rs:discard]`.
- Reads library data (`super::fill_run`), template settings (`agent_run::load_template`), and log tails (`super::log_tail`); creates run directories (`agent_run::prepare`) `[session.rs:prepare_within]`, `[session.rs:view]`.
- Spawns a background thread calling `agent_run::spawn_prepared`, `run.wait()`, and `run_report` `[session.rs:start]`.
- Signals cancellation on active runs via `cancel.cancel()` `[session.rs:cancel]`.

## Verification
- Run: `cargo test --locked --workspace`
