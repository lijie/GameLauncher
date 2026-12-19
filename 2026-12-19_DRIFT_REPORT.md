# EGM Drift Report — 2026-12-19

> **Resolution Status (2026-12-19)**: All 3 `Code change` items (`src/agent_run/headless.rs`, `src/main.rs`, `src/saves/handoff.rs`) and all 43 `Design correction` items across the 15 `README.md` contracts have been applied and verified. The 1 `Accept deviation` item (`COM0`/`LPT0` filtering in `src/save_archive.rs` vs `src/update.rs`) is documented in `src/README.md`.

Audit of all 16 EGM contract/blueprint `README.md` files in `G:\p\GameLauncher` against current source code, plus an automated citation check (`789` `[file:symbol]` citations checked; `0` missing files; `3` dotted JSON paths in `desktop/README.md`: `theme.cssVars` and `dependencies.desktop-native`).

**Summary**: 3 `High`, 16 `Medium`, 28 `Low` findings across 15 contracts (`desktop/ext/README.md`: no drift).
- **Proposed `Code change` (3 items)**:
  1. `[High]` `src/agent_run/headless.rs:114-117` — root `run_dir/manifest.json` fast path follows symlinks/reparse points via `expected.is_file()`.
  2. `[Medium]` `src/main.rs:22,484-490` — CLI `--log-level` defaults to `"info"`, shadowing `GAME_LAUNCHER_LOG`.
  3. `[Medium]` `src/saves/handoff.rs:162-169,196` — `retry_drive` does not sort pending save versions globally oldest-first across associated folders.
- **Proposed `Accept deviation` (1 item)**: `src/save_archive.rs:374-403` vs `src/update.rs:62-64` (`COM0`/`LPT0` filtering inconsistency).
- **Proposed `Design correction` (43 items)**: Doc precision updates listed below.

---

## README.md

*   **[High] Unexplained deviation**: Pre-existing desktop usage instructions name a removed button (`PlayGame`) and claim arrow-key navigation that does not exist in the `nsh` desktop app.
    *   Design: `README.md:59` instructs: "点击卡片或用左右方向键切换游戏，再点击 `PlayGame` 启动。使用键盘时，按 Tab 从卡片移到 `PlayGame`，再按 Enter 启动。"
    *   Code: `desktop/src/library.tsx:266` labels the launch button `"启动游戏"` (no `PlayGame` exists anywhere in `desktop/src/`), and `desktop/src/` has no `ArrowLeft`/`ArrowRight` key handling at all (only `onKeyDown={() => updates.touch()}` in `desktop/src/shell.tsx:52`).
    *   Priority: User-facing instructions describe a nonexistent button label and nonexistent keyboard shortcut, directly breaking user expectations.
    *   Proposed action: Design correction

*   **[Medium] Unexplained deviation**: `desktop.log` is listed directly under `<data_dir>` instead of `<data_dir>/logs/desktop.log`.
    *   Design: `README.md:154` lists persistent state as "`<data_dir>` (`library.sqlite3`, `launcher.lock`, `logs.json`, `logs/*.log`, `desktop.log`, `update-check.log`, `update-error.log`, `update-blocked`, ...)".
    *   Code: `desktop/ext/desktop-native/src/logs.rs:3,438` writes the desktop log to `<data_dir>/logs/desktop.log`, not `<data_dir>/desktop.log`.
    *   Priority: Gives the wrong filesystem path for the primary desktop diagnostic log.
    *   Proposed action: Design correction

*   **[Low] Unexplained deviation**: Two Blueprint citation anchors reference synthetic label names rather than literal symbols in their target files.
    *   Design: `README.md:154` cites `[src/bin/game-launcher-updater.rs:data_files]` and `README.md:157` cites `[scripts/publish_common.ps1:constants]`.
    *   Code: Neither `data_files` appears in `src/bin/game-launcher-updater.rs` (lines 1-268) nor `constants` appears in `scripts/publish_common.ps1` (lines 1-125; top-level `$repository`, `$keyPath`, and `$versionPattern` are defined at lines 2-4).
    *   Priority: Synthetic source anchors reduce traceability of the EGM Blueprint sections without reflecting a runtime bug.
    *   Proposed action: Design correction

## src/agent_run/README.md

*   **[High] Unexplained deviation**: `locate_manifest()` follows symlinks/reparse points for the root `run_dir/manifest.json` fast path despite the contract claiming links are not followed.
    *   Design: `src/agent_run/README.md:23` (`locate_manifest()` prefers `run_dir/manifest.json` directly; otherwise scans subdirectories to `SEARCH_DEPTH = 2` without following links).
    *   Code: `src/agent_run/headless.rs:114-117` (`if expected.is_file()` uses `fs::metadata`, which follows symlinks/reparse points, contradicting the doc comment at `src/agent_run/headless.rs:112`; only `scan()` at `src/agent_run/headless.rs:154` uses non-following `entry.file_type()`).
    *   Priority: A symlink or reparse point at `run_dir/manifest.json` can escape the run directory and be accepted as `Located::Found`.
    *   Proposed action: Code change

*   **[Low] Unexplained deviation**: `locate_manifest()` returns `Located::Unreadable` only when reading the top-level `run_dir` fails; unreadable subdirectories are silently skipped.
    *   Design: `src/agent_run/README.md:23` (states `locate_manifest()` returns `Unreadable` if `read_dir` fails).
    *   Code: `src/agent_run/headless.rs:120-125` (returns `Unreadable` for `run_dir`), while `src/agent_run/headless.rs:149-151` (`let Ok(entries) = fs::read_dir(dir) else { return; };`) silently ignores unreadable subdirectories.
    *   Priority: Subdirectory read errors can be masked as `NoManifest` or miss `Ambiguous` candidates.
    *   Proposed action: Design correction

*   **[Low] Unexplained deviation**: `spawn_prepared()` deletes `prepared.dir` on any `acquire()` error (not only `WouldBlock`/`Busy`), and `prepare()` calls `prune()` before running `plan`/`invocation` (so pruning occurs even if `prepare()` fails and deletes its own dir).
    *   Design: `src/agent_run/README.md:26` (`prepare()` cleans up the created run dir on error; `spawn_prepared()` deletes `prepared.dir` and returns `Busy` on `WouldBlock` when acquiring `run.lock`).
    *   Code: `src/agent_run/run.rs:230` (prunes before `plan`/`invocation` and error cleanup at lines 265-267) and `src/agent_run/run.rs:276-282` (deletes `prepared.dir` on any `Err(error)` from `acquire`).
    *   Priority: Minor inaccuracy regarding error-path cleanup and pruning side-effect timing.
    *   Proposed action: Design correction

*   **[Low] Unexplained deviation**: `Run::wait()` returns the actual exit code from `child.wait()` (not necessarily `CANCELLED_EXIT_CODE` / `TIMEOUT_EXIT_CODE`), and `settle()` can add a second bounded wait of up to `SETTLE` (10 s) after `child.kill()`.
    *   Design: `src/agent_run/README.md:28` (uses `CANCELLED_EXIT_CODE` / `TIMEOUT_EXIT_CODE`, waits up to `SETTLE` (10 s) before calling `child.kill()`, and terminates orphan processes left in the job).
    *   Code: `src/agent_run/run.rs:362-381` (passes `code` to `terminate(&job, code as u32)`, waits up to `SETTLE`, kills, reads `exit_code` from `child.wait()`, terminates orphans with code `1`, then calls `settle(&job)` at `src/agent_run/run.rs:662-667`, which waits up to another `SETTLE`).
    *   Priority: Minor ambiguity about the reported `Ended.exit_code` and worst-case shutdown latency.
    *   Proposed action: Design correction

## src/library/README.md

*   **[High] Unexplained deviation**: Removed favorite authors are not kept deleted on conflict (and re-adding restores them).
    *   Design: `src/library/README.md:37` states "`authors.rs` derives deterministic 32-char IDs from `folded(name)` and `homepage_key(homepage)`, enforces `rating <= 5`, and keeps removed authors deleted on conflict".
    *   Code: `src/library/authors.rs:95` runs `ON CONFLICT(id) DO UPDATE SET deleted = 0`, reviving a removed author on re-add. During sync, when one device removes an author (`deleted: true`) and another concurrently edits it, `src/library/cheat_sync/merge.rs:84` drops `deleted` and emits a `/deleted` conflict, and `src/library/cheat_sync.rs:217-222` (`author_body`/`settled`) strips `conflicts` for `AuthorBody`, keeping the author alive rather than deleted.
    *   Priority: Directly contradicts both SQL conflict handling and three-way sync merge behavior for deleted favorite authors.
    *   Proposed action: Design correction

*   **[Medium] Unexplained deviation**: `clean_drive` deletes purged `versions/` and `notes/` directories before scanning manifests (and Side Effects omits those directory removals).
    *   Design: `src/library/README.md:36` claims `cheat_sync.rs` "aborts `clean_drive` if any manifest is unreadable", and `src/library/README.md:46` states Drive cleanup "removes freed/purged objects".
    *   Code: `src/library/cheat_sync.rs:614-645` calls `fs::remove_dir_all` on `Cheats/Resources/<resource>/{versions,notes}` for all purged resources (line 619) *before* scanning manifests (line 645); an unreadable manifest only aborts object deletion and `cheat_sync_freed` cleanup (lines 645-658).
    *   Priority: Purged manifest and note directories are already deleted on Drive even when an unreadable manifest aborts object reclamation.
    *   Proposed action: Design correction

*   **[Low] Unexplained deviation**: Only `cheat_versions` has a composite FK, and `pub(super) fn cheat_entry` is omitted from `catalog.rs` interface.
    *   Design: `src/library/README.md:15` omits `Library::cheat_entry`, and `src/library/README.md:35` states "`catalog.rs` stores `cheat_resources` and `cheat_versions` with composite FKs".
    *   Code: `src/library/catalog.rs:19` defines the only composite FK (`FOREIGN KEY(resource_id, parent_id) REFERENCES cheat_versions(resource_id, id)`); `cheat_resources` only has a single-column FK on `entry_id`, and `pub(super) fn cheat_entry` exists at `src/library/catalog.rs:169`.
    *   Priority: Minor schema-constraint inaccuracy and missing `pub(super)` helper in the interface list.
    *   Proposed action: Design correction

*   **[Low] Unexplained deviation**: `packages.rs` allows omitted `compatibility`, strips private paths in raw ZIPs, and omits `deny_unknown_fields` on `Revision`.
    *   Design: `src/library/README.md:41` states "`packages.rs` enforces `MANIFEST_LIMIT = 4 MiB`, `schemaVersion == 1`, `#[serde(deny_unknown_fields)]`, `compatibility == "unverified"`, no private paths, and SHA-256 verification in `read_original`".
    *   Code: `src/library/packages.rs:505` checks `m.compatibility.as_deref().is_none_or(|v| v == "unverified")` (defaulting omitted values to `"unverified"` at line 512); `src/library/packages.rs:256` silently strips private paths in raw `.zip` imports without `manifest.json` instead of rejecting them (only `Manifest::validate` at line 133 rejects them); and `Revision` at `src/library/packages.rs:331` lacks `deny_unknown_fields` (present only on `GameHint` line 41 and `Manifest` line 49).
    *   Priority: Overstates validation strictness for omitted `compatibility`, raw ZIP private paths, and `Revision` parsing.
    *   Proposed action: Design correction

*   **[Low] Unexplained deviation**: Missing `entries_with_possible_shared_saves` table and `import::run` post-import Drive sync side effect.
    *   Design: `src/library/README.md:45` lists migrated tables without `entries_with_possible_shared_saves`, and `src/library/README.md:48` describes `import::run` side effects as only dry-run backup and stdout/stderr printing.
    *   Code: `src/library/drive.rs:35-38` creates and populates `entries_with_possible_shared_saves` (also inserted into by `src/library/sync.rs:392`); `src/library/import.rs:166-172` invokes `library.sync_configured_entries()` when `!dry_run` and any row changed `"name"` or `"cover"`.
    *   Priority: Leaves a migrated table and a Drive synchronization side effect of non-dry-run imports undocumented.
    *   Proposed action: Design correction

## src/README.md

*   **[Medium] Unexplained deviation**: `reference::Layout::save` does not enforce hotkey mutual exclusion against `screenshots.json` — only `screenshots::Settings::save` checks the opposite file on save, while `reference.rs` relies on callers invoking `Shortcut::check` separately.
    *   Design: `src/README.md:40` — "`reference.rs` and `screenshots.rs` enforce mutually exclusive hotkeys (`screenshots.json` vs `reference.json`)".
    *   Code: `src/reference.rs:175-181` (`Layout::save` only calls `self.validate()?`, never `Shortcut::check(data)`); compare `src/screenshots.rs:94-101` (`Settings::save` checks `Layout::load(data).shortcut`).
    *   Priority: A caller that invokes `Layout::save` directly can persist a hotkey that collides with the active screenshot shortcut.
    *   Proposed action: Design correction

*   **[Medium] Unexplained deviation**: `reference::recover` does not clamp recovered window rectangles onto visible monitors; it returns any grabbable rectangle unchanged (even if largely off-screen) and otherwise repositions the window to the top-right corner of the primary monitor.
    *   Design: `src/README.md:40` — "and clamp recovered window rectangles onto visible monitors".
    *   Code: `src/reference.rs:248-277` (`recover` returns `saved` verbatim whenever `grabbable(rect, monitor)` holds with `>= 64 px` horizontal and `>= 16 px` top-bar overlap, and otherwise moves it to the primary monitor's top-right with `MARGIN = 24`, shrinking only width/height to fit).
    *   Priority: Documenting clamping misleads callers about how partially off-screen rectangles and multi-monitor disconnects behave.
    *   Proposed action: Design correction

*   **[Medium] Unexplained deviation**: CLI `--log-level` defaults to `"info"`, so `main.rs::install_logging` shadows `GAME_LAUNCHER_LOG` whenever `--log-level` is omitted or valid.
    *   Design: `src/README.md:32` and `src/README.md:41` — "`main.rs` ... skips logging when neither `--log-file` nor `GAME_LAUNCHER_LOG_FILE` is set" and "`logging.rs` installs a global `OnceLock` logger rotating at 5 MiB (keeping 5 files), with `GAME_LAUNCHER_LOG` overriding `logs.json`" (no mention that CLI `--log-level` shadows `GAME_LAUNCHER_LOG`).
    *   Code: `src/main.rs:22` (`default_value = "info"`) and `src/main.rs:484-490` (`Level::parse(&cli.log_level).or_else(game_launcher::logging::env_level)` always resolves `Some(Level::Info)` before consulting `env_level()`).
    *   Priority: Support runs setting `GAME_LAUNCHER_LOG=debug` for CLI commands silently remain at `info` unless `--log-level` is also passed.
    *   Proposed action: Code change

*   **[Medium] Unexplained deviation**: `session.rs` captures a restore point only when a tool is requested (not on every launch), prepares/validates tools before touching saves, and passes `bInheritHandles = 0` and `CREATE_NO_WINDOW` as separate `CreateProcessW` arguments rather than a bitwise OR.
    *   Design: `src/README.md:34` — "`session.rs` acquires `saves::lock_game` and `ensure_game_idle` before touching saves; captures restore point and runs `Timing::BeforeGame` tools before starting the game; ... spawns workers with `bInheritHandles = 0 | CREATE_NO_WINDOW`".
    *   Code: `src/session.rs:435-440` (`tool_session::prepare` runs before `saves::prepare_for_launch` and returns `ToolBlocked` on failure), `src/session.rs:457-465` (`capture_restore_point` runs only when `request` is `Some(_)`), and `src/session.rs:231-232` (fifth argument `0`, sixth argument `CREATE_NO_WINDOW`).
    *   Priority: The README incorrectly implies every game launch creates a restore point and misstates the `CreateProcessW` flag expression.
    *   Proposed action: Design correction

*   **[Medium] Unexplained deviation**: `saves::validate_local_directory` uses only canonical/resolved checks (not lexical) and allows a local save folder inside `<data_dir>` outside `save-versions`/`save-backups`/`game-locks`; only `validate_separate_directories` checks both lexical and canonical overlap (between local and Drive/sync).
    *   Design: `src/README.md:36` — "`saves.rs` rejects overlapping local/data/lock/executable/Drive paths via lexical and canonical checks".
    *   Code: `src/saves.rs:224-245` (`validate_local_directory` calls only `resolved_path`, checks `!resolved_path(directory)?.starts_with(&resolved)`, checks bidirectional overlap with `save-versions`, `save-backups`, `game-locks`, and checks executable is not inside local); `src/saves.rs:247-259` (`validate_separate_directories` performs both lexical and canonical checks between `local` and `sync`).
    *   Priority: Callers cannot assume arbitrary paths inside `<data_dir>` are rejected or that `validate_local_directory` performs lexical overlap checks.
    *   Proposed action: Design correction

*   **[Low] Unexplained deviation**: Public crate re-export `WorkingDirectoryEdit` and public submodule `agent::session` are omitted from the interface list.
    *   Design: `src/README.md:16` (re-exports list from `lib.rs`) and `src/README.md:24` (`agent.rs` exports).
    *   Code: `src/lib.rs:18` (`pub use library::DirectoryEdit as WorkingDirectoryEdit;`) and `src/agent.rs:18` (`pub mod session;`).
    *   Priority: Crate consumers inspecting the README miss an exported type alias and submodule path.
    *   Proposed action: Design correction

*   **[Low] Unexplained deviation**: `Shortcut::validate` restricts non-function keys to ASCII letters/digits (`48..=57 | 65..=90`), not arbitrary non-function keys, and `MIN_OPACITY` is a module constant rather than an associated constant on `Layout`.
    *   Design: `src/README.md:26` — "`Layout` (`MIN_OPACITY = 0.3`, `load`, `validate`, `save`)" and `src/README.md:40` — "require `ctrl || alt` for non-function keys".
    *   Code: `src/reference.rs:130` (`pub const MIN_OPACITY: f64 = 0.3;` at module scope) and `src/reference.rs:203-210` (`matches!(self.key, 112..=135) || ((self.ctrl || self.alt) && matches!(self.key, 48..=57 | 65..=90))`).
    *   Priority: Minor contract precision mismatch that could trip up callers validating keys or referencing `Layout::MIN_OPACITY`.
    *   Proposed action: Design correction

*   **[Low] Unexplained deviation**: `main.rs` side effects from `Action::List`, `Action::Drive configure`, and `Action::Drive associate` invoking `sync_drive` (and printing warnings to stderr), and `session.rs` starting `screenshots::listen` during every tracked play session and killing the spawned game if `pending.confirm` fails, are omitted.
    *   Design: `src/README.md:32`, `src/README.md:34`, and `src/README.md:45-48`.
    *   Code: `src/main.rs:593`, `src/main.rs:619`, `src/main.rs:639` (`sync_drive(&directory)?`); `src/session.rs:292` (`crate::screenshots::listen(directory, id, game_pid)`); `src/session.rs:556-560` (`game.kill()` on session confirmation failure).
    *   Priority: Listing games triggers network/Drive sync writes rather than being read-only, which is worth noting in the contract.
    *   Proposed action: Design correction

*   **[Low] Unexplained deviation**: `logging::install` silently ignores the new `file` argument on subsequent calls, and `logging::Settings::save` does not create `<data_dir>` if missing.
    *   Design: `src/README.md:28` and `src/README.md:41`.
    *   Code: `src/logging.rs:119-123` (`if LOGGER.get().is_some() { set_level(level); return Ok(()); }`) and `src/logging.rs:274-279` (`NamedTempFile::new_in(data)` without `create_dir_all`).
    *   Priority: Minor undocumented precondition/behavior for callers using `logging` directly.
    *   Proposed action: Design correction

*   **[Low] Unexplained deviation**: `save_archive::valid_windows_name` rejects `COM1..9`/`LPT1..9`/`¹²³` but does not reject `COM0`/`LPT0` (unlike `update.rs::check_entry_path`).
    *   Design: `src/README.md:35` — "validates Windows names".
    *   Code: `src/save_archive.rs:374-403` (suffix match covers `"1".."9" | "¹" | "²" | "³"` only), versus `src/update.rs:62-64` (`"0123456789¹²³"`).
    *   Priority: Low-risk inconsistency in reserved Windows device-name filtering between save archives and update archives.
    *   Proposed action: Accept deviation

## src/saves/README.md

*   **[Medium] Unexplained deviation**: `retry_drive` does not copy pending versions globally oldest-first across merged/associated folders.
    *   Design: `src/saves/README.md:21` states "`retry_drive` enforces `library.ensure_game_idle(game)?`, copies pending versions oldest-first, and updates `drive_error` only when changed".
    *   Code: `src/saves/handoff.rs:162-169` concatenates per-folder lists from `save_archive::list` (which sorts only within each folder at `src/save_archive.rs:126`) without sorting across folders, so `retry_drive` at `src/saves/handoff.rs:196` (`.into_iter().rev()`) replicates versions oldest-first per folder in reverse folder order rather than globally oldest-first when a game has associated entries.
    *   Priority: For merged games with multiple local version folders, Drive replication order can diverge from chronological oldest-first order (unlike `save_status` at line 66, which sorts across folders).
    *   Proposed action: Code change

*   **[Medium] Unexplained deviation**: `prepare_for_launch` folds unpublished local versions into `history` after validating `seen_heads` and before checking `complete`.
    *   Design: `src/saves/README.md:24` omits that `ShareLocal`/`ShareVersion` adds unpublished local versions into `history` after comparing `seen_heads` against Drive-only heads and before checking `complete`.
    *   Code: `src/saves/handoff.rs:454-471` checks `history.heads() == seen` on Drive-only history (line 458), then appends local versions where `!was_written(...)` (lines 465-467), and only afterwards computes `complete` and `heads` used as snapshot parents.
    *   Priority: Unpublished local versions can cause share choices to fail completeness checks or introduce extra parents even when `seen_heads` matched Drive.
    *   Proposed action: Design correction

*   **[Medium] Unexplained deviation**: Omitted `prepare_for_launch` guards/side effects and overbroad `SavePrompt.can_share` invariant.
    *   Design: `src/saves/README.md:24` and `src/saves/README.md:26` state `ContinueLocal`/`ShareLocal` require `has_save`, `StartNew` requires `!has_save`, and "`SavePrompt.can_share` is `complete && (has_save || !versions.is_empty())`".
    *   Code: `src/saves/handoff.rs:390-445` skips `ContinueLocal`/`StartNew` `has_save` checks when Drive or `save_directory` is unconfigured; `StartNew` clears saved lineage via `library.record_save_base(game, None, None)?` (line 418); `has_save` treats `fingerprint` errors as `true` (line 410); `History::read` errors return `Ready` for `Automatic` when `has_save` (line 432); and three `SavePrompt` sites hardcode `can_share: false` (lines 401, 442, 524), with auto-restore failure also clearing `heads` to `Vec::new()` (line 526).
    *   Priority: Documenting `can_share` unconditionally and omitting `StartNew`'s base reset and `has_save`'s error fallback misrepresents the launch-gate contract.
    *   Proposed action: Design correction

*   **[Low] Unexplained deviation**: `save_snapshot` resets both `local_error` and `drive_error` on local success before calling `retry_drive`.
    *   Design: `src/saves/README.md:22` and `src/saves/README.md:29` omit how `save_snapshot` updates `local_error` and `drive_error` around `retry_drive`.
    *   Code: `src/saves/handoff.rs:255-262` records `local_error` while preserving `drive_error` on local snapshot failure, and clears both `(None, None)` on local success before invoking `let _ = retry_drive(...)`.
    *   Priority: Clarifies why stale `drive_error` values are cleared (and then potentially re-recorded by `retry_drive`) on every successful local snapshot.
    *   Proposed action: Design correction

## src/library/packages/README.md

*   **[Medium] Unexplained deviation**: `inspect_originals` does not check that `entry_kind` matches the resource's declared kind (`metadata.kind` or `imported_metadata.kind`).
    *   Design: `src/library/packages/README.md:31` (`inspect_originals` and `create_runtime_copy` require valid `entry_path`, matching `entry_kind`, passing `check_files`, and readable originals).
    *   Code: `src/library/packages/copies.rs:83-100` (`inspect_originals` only requires `entry_kind(entry).context("无效运行入口")?` without loading `cheat_resources` or comparing against `metadata.kind`; only `create_runtime_copy` at `src/library/packages/copies.rs:108-123` enforces `entry_kind(entry) == Some(metadata.kind)`).
    *   Priority: Callers relying on `inspect_originals` cannot assume the entry file extension matches the parent resource's metadata kind.
    *   Proposed action: Design correction

*   **[Medium] Unexplained deviation**: Side Effects omits the `cheat_objects` SQLite table read and written by `copies.rs` and `migration.rs`.
    *   Design: `src/library/packages/README.md:45` (lists `local_cheat_trust`, `cheat_versions`, `cheat_resources`, `cheat_timing`, `cheat_defaults`, `cheat_notes`, `cheat_authors`, `games`, `entry_revisions`, `entry_links`, and `entries_with_possible_shared_saves`, omitting `cheat_objects`).
    *   Code: `src/library/packages/copies.rs:95`, `src/library/packages/copies.rs:127`, `src/library/packages/copies.rs:210`, `src/library/packages/migration.rs:849` (reads via `read_original`/`write_originals` and inserts via `store_objects` into `cheat_objects` at `src/library/packages.rs:628`).
    *   Priority: `cheat_objects` stores the raw binary payloads for all cheat files, so omitting it hides a core storage side effect.
    *   Proposed action: Design correction

*   **[Low] Unexplained deviation**: `check_path` only rejects `COM`/`LPT` followed by a single character in `"0123456789¹²³"`, not arbitrary `COM*`/`LPT*` names.
    *   Design: `src/library/packages/README.md:36` (claims `check_path` forbids Windows reserved device names `COM*`/`LPT*`).
    *   Code: `src/library/packages/input.rs:24-27` (`stem.strip_prefix(p).is_some_and(|n| n.chars().count() == 1 && "0123456789¹²³".contains(n))`).
    *   Priority: Minor overbroad shorthand in the reserved-name invariant.
    *   Proposed action: Design correction

*   **[Low] Unexplained deviation**: `private_path` matches `.env.*`, `*.log`, and `*.log.*`, not arbitrary `*.log*` segments, and omits documenting `.env.*`.
    *   Design: `src/library/packages/README.md:39` (states `private_path` filters `.env`, `.cache`, `.git`, `.ssh`, and `*.log*` segments).
    *   Code: `src/library/packages/input.rs:159-162` (matches exact `.env`/`.cache`/`.git`/`.ssh`, `p.starts_with(".env.")`, `p.ends_with(".log")`, or `p.contains(".log.")`, so e.g. `foo.login` or `foo.logger` is not excluded).
    *   Priority: Minor inaccuracy that could mislead callers about which filenames are filtered.
    *   Proposed action: Design correction

*   **[Low] Unexplained deviation**: `import_cheat_export` only verifies packages via `validate_package`/`check_package` for newly imported versions with content, skipping already-present versions and deleted resources.
    *   Design: `src/library/packages/README.md:43` (states `import_cheat_export` verifies every package on disk matches the index fingerprint via `check_package`).
    *   Code: `src/library/packages/migration.rs:752-755` (returns early on deleted resources) and `src/library/packages/migration.rs:834-837` (returns early when the version ID already exists in `cheat_versions`, before lines 844-848).
    *   Priority: Slightly overbroad integrity guarantee when re-importing exports containing existing or deleted entries.
    *   Proposed action: Design correction

*   **[Low] Unexplained deviation**: `fingerprint` falls back to `"tree-v1:{digest}"` for any tree that is not length-1 containing `entry` (including empty trees or single-file trees missing `entry`), not solely multi-file trees.
    *   Design: `src/library/packages/README.md:29` (describes raw hash/`trainer:{hash}` for single-file entries and `"tree-v1:{digest}"` for multi-file trees).
    *   Code: `src/library/packages/copies.rs:59-67` (guards on `tree.len() == 1 && tree.contains_key(entry)` and otherwise returns `format!("tree-v1:{}", digest(&bytes))`).
    *   Priority: Minor precision gap for deleted-entry or empty-tree edge cases.
    *   Proposed action: Design correction

*   **[Low] Unexplained deviation**: Minor undocumented filtering/validation behaviors: `list` excludes `README.md` (case-insensitive), `save_personal_version` strips previously included files that match `private_path`, and `archive` also enforces `file.metadata()?.len() <= LIMIT`, `zip.len() <= MAX_FILES`, and exact decompressed byte count matching header `size`.
    *   Design: `src/library/packages/README.md:34`, `src/library/packages/README.md:39-40` (omits these rules).
    *   Code: `src/library/packages/input.rs:108-112`, `src/library/packages/copies.rs:194`, `src/library/packages/input.rs:168`, `src/library/packages/input.rs:172`, `src/library/packages/input.rs:200`.
    *   Priority: Useful edge-case behaviors are omitted without contradicting existing guarantees.
    *   Proposed action: Design correction

## src/library/cheat_sync/README.md

*   **[Medium] Unexplained deviation**: `take_conflicts` unconditionally removes the `conflicts` key from any JSON object, even when its value is not an array.
    *   Design: `src/library/cheat_sync/README.md:24` (`take_conflicts` strips `conflicts` only when the body is an object with an array `conflicts` field).
    *   Code: `src/library/cheat_sync/merge.rs:27-29` (`object.remove(CONFLICTS)` executes before matching `Some(Value::Array(conflicts))`, so a non-array `conflicts` value is still removed from `body`; only extracting pairs is skipped).
    *   Priority: A malformed non-array `conflicts` field is silently deleted instead of being left untouched as documented.
    *   Proposed action: Design correction

*   **[Low] Unexplained deviation**: `merge` silently omits `conflicts` when the merged root value is not a JSON object.
    *   Design: `src/library/cheat_sync/README.md:9`, `src/library/cheat_sync/README.md:22` (states `merge` emits optional `conflicts` array written "only when non-empty", without noting `merged` must be a JSON object).
    *   Code: `src/library/cheat_sync/merge.rs:101-105` (inserts `CONFLICTS` only when `!conflicts.is_empty() && let Some(object) = merged.as_object_mut()`).
    *   Priority: Minor precision gap because non-object values cannot hold a `conflicts` key.
    *   Proposed action: Design correction

## src/agent/README.md

*   **[Medium] Unexplained deviation**: `summary()` rewrites `"succeeded"` to `"rejected"` only when validation did not pass (`!checked`), not when `manifest_path` is `None`.
    *   Design: `src/agent/README.md:25` (`can_import` is true only when `validation.errors` is an empty array and `manifest_path` is `Some`, rewriting `"succeeded"` to `"rejected"` otherwise).
    *   Code: `src/agent/session.rs:383-389` (`view.can_import = checked && view.manifest_path.is_some();` followed by `if view.status == Some("succeeded") && !checked { view.status = Some("rejected"); }`).
    *   Priority: If `validation` passed while `manifest_path` is `None`, `can_import` is `false` yet `status` stays `"succeeded"` instead of becoming `"rejected"`.
    *   Proposed action: Design correction

*   **[Low] Unexplained deviation**: `cancel()` on `Held::Ready` deletes the run directory and clears `run_dir`/`log_path`, leaving `prompt_path` set to the deleted path; and `prepare_within()` holds the `SESSION` lock while calling `super::fill_run`.
    *   Design: `src/agent/README.md:21`, `src/agent/README.md:23` (states lock is dropped before `agent_run::load_template` and `agent_run::prepare`, and that `Ready` cancel clears `run_dir`/`log_path`, without mentioning the lock-held `fill_run` call or retained `prompt_path`).
    *   Code: `src/agent/session.rs:161-185` (`super::fill_run` executes before `drop(slot)`) and `src/agent/session.rs:307-318` (`run_dir = None` and `log_path = None` after `remove_dir`, leaving `prompt_path` untouched).
    *   Priority: Callers inspecting `View` after cancelling a prepared run see a dangling `prompt_path`, and `SESSION` stays locked during library I/O in `fill_run`.
    *   Proposed action: Design correction

## src/bin/README.md

*   **[Medium] Unexplained deviation**: Updater does not clean up marker or backup files in `stage`.
    *   Design: `src/bin/README.md:26` claims the updater "writes/cleans up marker files in `stage` and `data/<stage_file_name>`".
    *   Code: `src/bin/game-launcher-updater.rs:136-137` only removes `data/<stage_file_name>/snapshot.sqlite3` and the empty `data/<stage_file_name>` directory on success (ignoring errors); no marker files (`replacing`, `testing`, `ready`, `commit`, `restored`) or other artifacts in `stage` are deleted.
    *   Priority: Assuming the updater removes `stage` markers can cause stale staging artifacts to be overlooked or host-side cleanup to be omitted.
    *   Proposed action: Design correction

*   **[Low] Unexplained deviation**: `trial` also kills/waits and reports `"Startup timed out"` on commit-write and `try_wait` errors, and exits immediately without killing on early child exit.
    *   Design: `src/bin/README.md:20` states "`trial` spawns `root/LAUNCHER --update-trial <stage>`, polls up to 600 × 100 ms for `stage/ready`, writes `stage/commit` (`b"ok"`), and kills/waits the child on timeout".
    *   Code: `src/bin/game-launcher-updater.rs:42-56` returns `"Startup failed {status}"` immediately on `Ok(Some(status))` without killing, and breaks out to `child.kill(); child.wait()?; anyhow::bail!("Startup timed out")` on `fs::write("commit")` failure (line 43) or `try_wait()` `Err` (line 51) as well as timeout.
    *   Priority: Logs showing `"Startup timed out"` can actually mask a commit-marker write failure or process-status polling error.
    *   Proposed action: Design correction

*   **[Low] Unexplained deviation**: Rollback relocates original DB files into `data/<stage_file_name>/` and skips `stage/restored` if DB rollback fails.
    *   Design: `src/bin/README.md:10` and `src/bin/README.md:18` state DB files (`-wal`, `-shm`, `-journal`, main file) are rolled back when `ran == true` and `stage/restored` is written when file rollback reports zero failures, omitting where original DB files go and how DB rollback errors interact with `stage/restored`.
    *   Code: `src/bin/game-launcher-updater.rs:122-133` renames existing DB files into `recovery.join(file)` (`data/<stage_file_name>/library.sqlite3{suffix}`) and calls `replace_file(&snapshot, &db)?;` before checking `failures.is_empty()` and writing `stage/restored`; a DB rollback error returns early via `?`, leaving `stage/restored` absent and preventing the `--update-failed` restart check at line 189.
    *   Priority: Operators debugging a failed rollback need to know where the original database files were moved and that DB restore errors suppress `stage/restored`.
    *   Proposed action: Design correction

*   **[Low] Unexplained deviation**: `replace_file` performs 50 total attempts (49 retries/sleeps), not 50 retries.
    *   Design: `src/bin/README.md:21` states "`replace_file` retries `fs::rename` up to 50 times (100 ms sleep)".
    *   Code: `src/bin/game-launcher-updater.rs:61-65` iterates `for attempt in 0..50` and sleeps only while `attempt < 49`, giving 50 attempts (49 retries, 4.9 s max sleep).
    *   Priority: Minor off-by-one discrepancy slightly overstates the retry count and sleep budget.
    *   Proposed action: Design correction

## src/screenshots/README.md

*   **[Low] Unexplained deviation**: `session.Close()` and `pool.Close()` are skipped if `pool.FrameArrived(...)` fails.
    *   Design: `src/screenshots/README.md:15` states "`capture` ... Always calls `RemoveFrameArrived`, `session.Close()`, and `pool.Close()` (ignoring errors)".
    *   Code: `src/screenshots/capture.rs:80-83` registers `FrameArrived` after creating `pool` and `session`; if registration returns `Err`, `?` exits before lines 104-106 so neither `session.Close()` nor `pool.Close()` is explicitly invoked.
    *   Priority: Slightly overstates guaranteed explicit WinRT cleanup on the `FrameArrived` error path.
    *   Proposed action: Design correction

## desktop/README.md

*   **[Medium] Unexplained deviation**: `build_release.ps1` output location and contents are misdescribed ("adds ... beside those files" and "release notes").
    *   Design: `desktop/README.md:25-27` claims `nsh package --target windows` writes the runner, bundle, `dxcompiler.dll`, and its licenses to `.nsh/out/game-launcher-nsh/`, and that `../scripts/build_release.ps1` "adds the CLI, the updater, the release notes and the Agent prompt templates beside those files."
    *   Code: `scripts/build_release.ps1:39-40,75,93-122` runs `nsh package --target windows --out target/nsh-package desktop` (not `.nsh/out/game-launcher-nsh/`) and assembles `target/packages/GameLauncher-<version>-windows-x64.zip` from `target/nsh-package/game-launcher-nsh/`; `docs/portable-release.txt:1-13` (copied as `README.txt`) contains setup/upgrade/usage instructions rather than release notes.
    *   Priority: Misleads contributors about where the packaged release artifacts are written and what `README.txt` contains.
    *   Proposed action: Design correction

*   **[Low] Unexplained deviation**: `updates.start()` side-effect description omits the conditions that suppress the automatic startup check.
    *   Design: `desktop/README.md:55` states `updates.start()` "(checks updates when enabled)".
    *   Code: `desktop/src/updates.ts:233-243` skips calling `check(false)` not only when `!enabled`, but also when `Storage.getItem("automatic-updates")` throws or returns `"off"`, or when `info.result` is `"updated"` or `"failed"`.
    *   Priority: Minor precision gap that only matters when debugging why a launch did not auto-check for updates.
    *   Proposed action: Design correction

*   **[Low] Unexplained deviation**: Inconsistent relative path for `scripts/update_nsh.ps1`.
    *   Design: `desktop/README.md:34` references `scripts/update_nsh.ps1` while `desktop/README.md:26` uses `../scripts/build_release.ps1`.
    *   Code: The script lives at repo root `scripts/update_nsh.ps1`, so from `desktop/` the relative path is `../scripts/update_nsh.ps1`.
    *   Priority: Minor documentation path inconsistency inside a subdirectory README.
    *   Proposed action: Design correction

*   **[Low] Unexplained deviation**: `desktop/README.md:19` vs `scripts/update_nsh.ps1:41` disagree on what `nsh check` checks (type check vs `cargo check`).
    *   Design: `desktop/README.md:19` says `nsh check` "type checks App.tsx against the declarations generated from the crate".
    *   Code: `scripts/update_nsh.ps1:41` documents `# nsh check runs cargo check on the app's Rust crates.`
    *   Priority: Slightly inaccurate command summary that could confuse developers expecting only TS checks or only Rust checks.
    *   Proposed action: Design correction

## desktop/src/README.md

*   **[Medium] Unexplained deviation**: Native API singleton and unchecked-JSON-cast invariants are inaccurate.
    *   Design: `desktop/src/README.md:36` states: "Native API factories (`nativeLibraryApi`, `nativeSavesApi`, `nativeCoversApi`, `nativeLogsApi`, `nativeUpdatesApi`, `nativeCheatsApi`, `nativeReference`) cache lazy module-level singletons; `cheats-api.ts` casts native JSON values without runtime validation `[desktop-client.ts:shared]`, `[library-api.ts:nativeLibraryApi]`, `[cheats-api.ts:json]`."
    *   Code: `nativeReference` (`desktop/src/reference-controller.ts:199`) is a controller singleton, not an API factory; the actual API factory is `nativeReferenceApi` (`desktop/src/reference-api.ts:32-47`), which returns a new object on every call without caching a singleton. Furthermore, `cheats-api.ts:230-232` is not the only wrapper doing unchecked JSON casts: `library-api.ts:72-75` and `reference-api.ts:35-41` also cast native return values directly with `as` without runtime validation.
    *   Priority: Directly misstates which module caches singletons and which IPC boundaries lack runtime validation.
    *   Proposed action: Design correction

*   **[Medium] Unexplained deviation**: `RunPanel` auto-prepare and 700 ms polling ownership are misattributed.
    *   Design: `desktop/src/README.md:46` states: "`RunPanel` auto-prepares at most once per `game.id` when `phase === "idle"`, polls `agentView()` every 700 ms only while `running`, and enables `run-import` only when `view.canImport` and `view.manifestPath` are present `[agent-run-ui.tsx:createRunState]`, `[agent-run-ui.tsx:RunPanel]`."
    *   Code: In `desktop/src/agent-run-ui.tsx:180-255`, `createRunState` (owned by `CheatsPage` at `desktop/src/cheats.tsx:990`) runs the 700 ms `agentView()` polling interval while `view()?.phase === "running"`, so polling continues even when `RunPanel` is closed. Moreover, `run.preparedGame` (`agent-run-ui.tsx:274-279`) tracks only a single game ID (not a per-game history) and is cleared whenever `run.reset()` is called (`cheats.tsx:1032,1260`).
    *   Priority: Misleads readers about background polling lifetime and repeated auto-preparation behavior when switching or reopening games.
    *   Proposed action: Design correction

*   **[Low] Unexplained deviation**: `updates.ts` install loop invariant omits the `immediate` (`installNow()`) fast path, and `cheat-ui.tsx` style constants (`cardClass`, `rowClass`, `columnClass`, `smallButton`, `multiInput`) are omitted from Interface.
    *   Design: `desktop/src/README.md:42` and `desktop/src/README.md:33`.
    *   Code: `desktop/src/updates.ts:127-146` skips both the idle wait and the 2.5 s notice delay when `immediate` is `true` (triggered via `installNow()` at `updates.ts:281-287`).
    *   Priority: Minor omission on the manual install path and secondary exported style constants.
    *   Proposed action: Design correction

## desktop/ext/README.md

No drift detected.

## desktop/ext/desktop-native/README.md

*   **[Medium] Unexplained deviation**: Dependency summary omits four direct runtime dependencies (`anyhow`, `base64`, `log`, `serde_json`), `[dev-dependencies]` (`tokio`), and non-default feature flags (`default-features = false` on `nsh-base` and `reqwest`, plus `native-tls` on `reqwest`).
    *   Design: `desktop/ext/desktop-native/README.md:4` claims the crate depends on `nsh-core 0.10.0`, `nsh-base 0.10.0`, `game-launcher` (`../../..`), `reqwest 0.13`, `serde`, `url`, `tempfile`, and `windows-sys`.
    *   Code: `desktop/ext/desktop-native/Cargo.toml:11,13-16,18,30-31` also declares `anyhow = "1"`, `base64 = "0.21"`, `log = "0.4"`, `serde_json = "1"`, `[dev-dependencies]` `tokio = { version = "1", features = ["rt", "macros"] }`, and configures `nsh-base` (`default-features = false`) and `reqwest` (`default-features = false, features = ["native-tls"]`).
    *   Priority: Omitting four direct runtime crates and the TLS backend configuration gives an incomplete view of the crate's external dependency surface and build requirements.
    *   Proposed action: Design correction

## desktop/ext/desktop-native/src/README.md

*   **[Medium] Unexplained deviation**: Overbroad invariant claims all sync `Desktop` methods lock `self.library` and all async `Desktop` methods clone `directory` and reopen `gl::Library::open` on the blocking pool.
    *   Design: `desktop/ext/desktop-native/src/README.md:28` states: `Sync methods lock self.library: Mutex<gl::Library>, while async methods clone directory and reopen gl::Library::open on nsh's blocking pool [lib.rs:Desktop::library].`
    *   Code: `desktop/ext/desktop-native/src/lib.rs:63,216,223,233,449,604-862` — Only `games`, `library_overview`, `game_details`, `play_stats`, and `cover_image` lock `self.library`; sync helpers such as `open_cheat_engine_site`, `agent_open`, `reference_fullscreen`, `cover_*`, `log_*`, `ui_log`, `update_progress`, `install_update`, and `release_page` do not. Likewise, `choose_path`, `search_cover_games`, and `cover_grids` never clone `directory` or call `run()`, and `screenshot_settings`, `save_screenshot_settings`, `open_screenshots`, `agent_*`, `reference_state`/`choose`/`follow`/`check_shortcut`/`configure`, `update_start`, and `check_update` do not call `Library::open`.
    *   Priority: Misstating which methods reopen SQLite or hold the mutex can mislead contributors about lock contention, transaction scope, and blocking-pool usage.
    *   Proposed action: Design correction

*   **[Medium] Unexplained deviation**: `cheats::catalog_value` mutates the library on read by purging expired trash and logs purge errors to stderr via `eprintln!`, bypassing `logs.rs`.
    *   Design: `desktop/ext/desktop-native/src/README.md:40` lists mutating cheat entry points as `change_value`, `import_value`, and `export_value`, and `desktop/ext/desktop-native/src/README.md:32` omits trash-expiry purging on catalog reads.
    *   Code: `desktop/ext/desktop-native/src/cheats.rs:617-624` opens `Library` mutably and runs `library.purge_expired_cheats(now_ms())` before building the catalog, printing errors with `eprintln!("回收站到期清理失败 · {error:#}");` instead of `crate::logs::warn`.
    *   Priority: Hidden permanent deletion on a read API and unlogged stderr output are operationally important side effects when diagnosing missing trashed cheats.
    *   Proposed action: Design correction

*   **[Medium] Unexplained deviation**: Side Effects omits several file writes, directory creations, lock-file usage, and delayed cleanup deletions (and inaccurately groups file/folder dialogs under "Writes").
    *   Design: `desktop/ext/desktop-native/src/README.md:44` states: `Writes desktop.log (rotating), update-check.log, GAME_LAUNCHER_READY_FILE, reference.json, .launcher-update-* staging dirs, and native OS file/folder dialogs`.
    *   Code: `desktop/ext/desktop-native/src/logs.rs:279-283` writes `logs.json`; `desktop/ext/desktop-native/src/lib.rs:223-229` writes `screenshots.json`; `desktop/ext/desktop-native/src/updates.rs:84,107` creates/locks `launcher.lock`, line `104` writes `ready`, and lines `120,260-275` delete staged artifacts after `CLEANUP_DELAY`; `cheats.rs:773` and `logs.rs:307` call `create_dir_all` before spawning `explorer.exe`; `lib.rs:63` opens native dialogs rather than writing them.
    *   Priority: Incomplete disk-mutation accounting obscures persistent config files, lock files, and background deletions relevant to permissions and troubleshooting.
    *   Proposed action: Design correction

*   **[Low] Unexplained deviation**: Rotated log naming is ambiguous/inaccurate (`desktop.log + .1–.4` instead of `desktop.1.log`–`desktop.4.log`), and the default-level anchor points to `level_code` instead of `LEVEL`.
    *   Design: `desktop/ext/desktop-native/src/README.md:34`.
    *   Code: `desktop/ext/desktop-native/src/logs.rs:137` produces `desktop.1.log`–`desktop.4.log`; default `3` is on `static LEVEL: AtomicU8 = AtomicU8::new(3);` at `logs.rs:92`.
    *   Priority: Minor naming/anchor inaccuracy; exact filenames help support tooling locate rotated logs.
    *   Proposed action: Design correction

*   **[Low] Unexplained deviation**: `RawGrid` is listed alongside public `covers.rs` exports without marking it `pub(crate)`.
    *   Design: `desktop/ext/desktop-native/src/README.md:14-15`.
    *   Code: `desktop/ext/desktop-native/src/covers.rs:265` declares `pub(crate) struct RawGrid`.
    *   Priority: Minor visibility discrepancy with no runtime or JS-binding impact.
    *   Proposed action: Design correction

*   **[Low] Unexplained deviation**: `updates.rs` invariant omits `--update-failed` handling (ungated on `KEY.is_some()`), the 128 MiB ZIP cap (`LIMIT`), the 15 s commit-polling timeout, lock release/re-acquire behavior in `install()`, and that `.launcher-update-*` tempdir creation occurs before download/verification.
    *   Design: `desktop/ext/desktop-native/src/README.md:36`.
    *   Code: `desktop/ext/desktop-native/src/updates.rs:94,105-116,158-172,236-240`.
    *   Priority: Core update security guarantees are accurate, while these lifecycle and failure-path details are helpful omissions for maintainers editing the updater handshake.
    *   Proposed action: Design correction

*   **[Low] Unexplained deviation**: `covers.rs` invariant omits key trimming, `CRED_PERSIST_LOCAL_MACHINE` persistence scope, `401`/`403`/`404` status mapping, URL port/userinfo rejections, and `cover_grids` query filters.
    *   Design: `desktop/ext/desktop-native/src/README.md:33`.
    *   Code: `desktop/ext/desktop-native/src/covers.rs:121,131,227-232,281-283,321-327`.
    *   Priority: Main security and ranking rules match; these are secondary contract nuances useful for callers and reviewers.
    *   Proposed action: Design correction

*   **[Low] Unexplained deviation**: External dependency module list names a non-existent `game_launcher::cheats` module and omits directly used modules (`agent_run`, `authors`, `catalog`, `compatibility`, `tools`, `trash`).
    *   Design: `desktop/ext/desktop-native/src/README.md:24`.
    *   Code: `src/lib.rs:3-25` has no `cheats` module; `desktop/ext/desktop-native/src/cheats.rs:8-18,735-744` directly uses `agent_run`, `authors`, `catalog`, `compatibility`, `tools`, and `trash`.
    *   Priority: Low navigational inaccuracy when tracing dependencies from `desktop-native` into the root crate.
    *   Proposed action: Design correction

*   **[Low] Unexplained deviation**: Public `lib.rs` Interface omits `Desktop::new`, `BadgeProps`, and `BadgeEvent` (though `Desktop::new` appears in Invariants).
    *   Design: `desktop/ext/desktop-native/src/README.md:8,10`.
    *   Code: `desktop/ext/desktop-native/src/lib.rs:37,887,894`.
    *   Priority: Minor interface-listing omission with no behavioral mismatch.
    *   Proposed action: Design correction

## scripts/README.md

*   **[Medium] Unexplained deviation**: `build_release.ps1` places `docs/prompts/*.md` at the ZIP archive root (not under `docs/prompts/*.md`), derives the launcher executable name dynamically from `desktop/nsh.json`, builds Rust binaries with `+crt-static`, explicitly requires `nsh/app.json` and `nsh/bundle.nshc`, and recursively deletes `target/nsh-package` before packaging.
    *   Design: `scripts/README.md:20` — "presence of every required file (`game-launcher-nsh.exe`, `game-launcher.exe`, `game-launcher-updater.exe`, `dxcompiler.dll`, licenses, `README.txt`, `nsh/*`, `docs/prompts/*.md`)".
    *   Code: `scripts/build_release.ps1:112-114`, `89-91`, `69`, `106-110`, `73-75`.
    *   Priority: Readers inspecting the README get the wrong archive path for prompt files and miss the static-CRT portability invariant and destructive cleanup.
    *   Proposed action: Design correction

*   **[Low] Unexplained deviation**: Overview states "PowerShell 7" without noting that the three key-backup scripts require PowerShell 7.2+.
    *   Design: `scripts/README.md:4`.
    *   Code: `scripts/publish_key_backup.ps1:1`, `scripts/backup_publish_key.ps1:1`, and `scripts/restore_publish_key.ps1:1` require `#Requires -Version 7.2` (the other 8 scripts require `7.0`).
    *   Priority: Operators on PowerShell 7.0 or 7.1 cannot execute the backup/restore scripts.
    *   Proposed action: Design correction

*   **[Low] Unexplained deviation**: `sign_release.ps1` accepts leading zeros in `$Version` (unlike `publish_common.ps1::$versionPattern`), does not verify `$key.Algorithm.Algorithm -eq 'ECDSA_P256'` directly, requires `$env:LAUNCHER_UPDATE_PUBLIC_KEY` (omitted from its Interface line), and defaults `-Directory` to `$PSScriptRoot/../target/packages`.
    *   Design: `scripts/README.md:10` and `scripts/README.md:23`.
    *   Code: `scripts/sign_release.ps1:2,4,6-9`.
    *   Priority: Calling `sign_release.ps1` directly requires setting `LAUNCHER_UPDATE_PUBLIC_KEY` and uses looser version validation than the rest of the pipeline.
    *   Proposed action: Design correction

*   **[Low] Unexplained deviation**: `publish.ps1` omits `-DryRun` temporary test key generation, `target/releases/dry-run/$tag` output path, `LAUNCHER_UPDATE_PUBLIC_KEY` mismatch check, the `-Bump` commit file list and `--no-follow-tags` push, and that `Assert-BumpSource` is skipped under `-DryRun`.
    *   Design: `scripts/README.md:21` and `scripts/README.md:31`.
    *   Code: `scripts/publish.ps1:31-34,37,47-50,53-55,80,98`.
    *   Priority: Release operators running `-DryRun` or `-Bump` face undocumented behavior around temporary keys, dirty trees, and pushed refs.
    *   Proposed action: Design correction

*   **[Low] Unexplained deviation**: `publish_common.ps1` omits that `Save-SigningKey` rejects mismatches against `$env:LAUNCHER_UPDATE_PUBLIC_KEY`, `Find-GitHubCli` mutates `$env:Path` as a side effect, and `Initialize-GitHubCli` only invokes `winget` when `-Install` is passed.
    *   Design: `scripts/README.md:13` and `scripts/README.md:25`.
    *   Code: `scripts/publish_common.ps1:71,79-83,110-112`.
    *   Priority: Undocumented env-var check and `PATH` mutation can surprise scripts dot-sourcing `publish_common.ps1`.
    *   Proposed action: Design correction

*   **[Low] Unexplained deviation**: `restore_publish_key.ps1` `-VerifyOnly` checks `$env:LAUNCHER_UPDATE_PUBLIC_KEY`, and `setup_publish.ps1` silently reuses an existing key when run without flags and requires exact `'GENERATE'` confirmation when generating — neither invariant is documented.
    *   Design: `scripts/README.md:24` and `scripts/README.md:26`.
    *   Code: `scripts/restore_publish_key.ps1:10-15`; `scripts/setup_publish.ps1:23-24,31-33`.
    *   Priority: Minor undocumented lifecycle and verification behavior in key setup/restore scripts.
    *   Proposed action: Design correction

*   **[Low] Unexplained deviation**: `scripts/README.md:29` attributes `gh` web auth login alongside `[github_release.ps1:Publish-Release]`, but `gh auth login` is invoked only by `setup_publish.ps1`; and `update_nsh.ps1` runs `nsh upgrade stable` specifically, skips `nsh test` when `-SkipTest` is passed, and exits with code `1` on check/test failure.
    *   Design: `scripts/README.md:12` and `scripts/README.md:29`.
    *   Code: `scripts/setup_publish.ps1:17`; `scripts/update_nsh.ps1:27,50-56`.
    *   Priority: Minor attribution and CLI-contract inaccuracy that does not affect normal release execution.
    *   Proposed action: Design correction
