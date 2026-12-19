# src/bin

## Overview
Standalone Windows GUI-subsystem updater worker binary (`game-launcher-updater`) invoked during portable self-updates. Verifies the signed update ZIP, snapshots `library.sqlite3`, backs up and replaces installation files with `game-launcher-nsh.exe` last, runs a startup trial handshake, and rolls back files and database state on failure.

## Interface
- `#![windows_subsystem = "windows"]` GUI binary `[game-launcher-updater.rs:main]`
- `fn main() -> Result<()>` — takes positional arg 1 (`env::args_os().nth(1)`) as the launcher root directory; resolves staging dir from `current_exe()?.parent()` and data dir from `game_launcher::data_dir()?` `[game-launcher-updater.rs:main]`
- Staging artifacts: `latest.json`, `download.zip`, `previous/`, `replacing`, `testing`, `ready`, `commit`, `restored` `[game-launcher-updater.rs:run]`, `[game-launcher-updater.rs:replace]`, `[game-launcher-updater.rs:trial]`
- Data-dir artifacts: `library.sqlite3` (and `-wal`, `-shm`, `-journal` on rollback), `<stage_file_name>/snapshot.sqlite3`, `update-blocked`, `update-error.log`, updater log (`logging::path(&data, "updater")`), and `lock_file(data)` `[game-launcher-updater.rs:run]`, `[game-launcher-updater.rs:replace]`, `[game-launcher-updater.rs:main]`
- Internal helpers: `run`, `unpack`, `replace`, `trial`, `replace_file`, `ensure_parent` `[game-launcher-updater.rs:run]`, `[game-launcher-updater.rs:unpack]`, `[game-launcher-updater.rs:replace]`, `[game-launcher-updater.rs:trial]`, `[game-launcher-updater.rs:replace_file]`, `[game-launcher-updater.rs:ensure_parent]`

## Invariants
- Requires CLI arg 1, `stage.parent() == Some(root)`, and `stage` folder name starting with `.launcher-update-` `[game-launcher-updater.rs:main]`.
- Verifies `manifest.verify(&zip)?` before unpacking; polls `lock.try_lock()` up to 100 times (100 ms sleep) before failing with `"Launcher is busy"` `[game-launcher-updater.rs:run]`.
- `unpack` validates entries via `game_launcher::update::entries`, creates files exclusively with `File::create_new`, caps each file at `LIMIT`, and calls `sync_all()` `[game-launcher-updater.rs:unpack]`.
- `replace` requires non-existing `stage/previous` and `data/<stage_file_name>`, snapshots `library.sqlite3` via `VACUUM INTO`, and replaces `LAUNCHER` last `[game-launcher-updater.rs:replace]`.
- Rolls back DB files (`-wal`, `-shm`, `-journal`, main file) only when all files were installed (`ran == true`), moving originals into `data/<stage_file_name>/`; DB rollback errors return early before writing `stage/restored` (preventing `--update-failed` restart), and `stage/restored` is written only when file rollback reports zero failures `[game-launcher-updater.rs:replace]`.
- Writes `data/update-blocked` with `manifest.version` only when `run` fails after both `stage/testing` and `stage/restored` exist `[game-launcher-updater.rs:run]`.
- `trial` spawns `root/LAUNCHER --update-trial <stage>`, polls up to 600 × 100 ms for `stage/ready`, writes `stage/commit` (`b"ok"`), returns `"Startup failed {status}"` immediately on early child exit without killing, and kills/waits returning `"Startup timed out"` on commit-write failure, `try_wait` error, or timeout `[game-launcher-updater.rs:trial]`.
- `replace_file` performs up to 50 total `fs::rename` attempts (49 retries, 100 ms sleep) only on OS error codes `5 | 32 | 33` `[game-launcher-updater.rs:replace_file]`.
- On error, `main` spawns `root/LAUNCHER --update-failed` only if `!stage/replacing.exists() || stage/restored.exists()` `[game-launcher-updater.rs:main]`.

## Side Effects
- Installs global logger targeting `logging::path(&data, "updater")` and writes `data/update-error.log` on failure `[game-launcher-updater.rs:main]`.
- Locks `lock_file(data)`, snapshots `library.sqlite3` via `rusqlite` `VACUUM INTO`, backs up and overwrites installation files under `root`, writes marker files in `stage`, and on success removes only `data/<stage_file_name>/snapshot.sqlite3` and the empty `data/<stage_file_name>` directory (leaving `stage` markers untouched) `[game-launcher-updater.rs:run]`, `[game-launcher-updater.rs:unpack]`, `[game-launcher-updater.rs:replace]`.
- Spawns `root/LAUNCHER` with `--update-trial <stage>` or `--update-failed`, and may kill the trial child process on timeout/error `[game-launcher-updater.rs:trial]`, `[game-launcher-updater.rs:main]`.
- Writes `data/update-blocked` when a trial fails and rolls back cleanly `[game-launcher-updater.rs:run]`.

## Verification
- Run: `cargo test --locked --workspace`
