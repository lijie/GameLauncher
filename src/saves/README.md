# src/saves

## Overview
Save handoff and lineage state machine coordinating local save snapshots (`<data>/save-versions/<game>`), Google Drive shared version history, `.written` replication markers, conflict/branch detection, automatic safe restore, and explicit user launch choices.

## Interface
- `pub enum LaunchChoice` (`#[serde(tag = "kind", rename_all = "snake_case")]`: `Automatic`, `ContinueLocal`, `StartNew`, `ShareLocal { seen_heads }`, `ShareVersion { version, seen_heads }`, `Restore(RestoreSelection)`) `[handoff.rs:LaunchChoice]`
- `pub struct SavePrompt { pub message, pub local_save, pub can_share, pub versions, pub heads }` `[handoff.rs:SavePrompt]`
- `pub(crate) enum PreparedSave { Ready { restored, notice }, Choice(SavePrompt) }` `[handoff.rs:PreparedSave]`
- `pub struct SaveStatus { pub directory, pub local_directory, pub drive_configured, pub legacy_folder_id, pub latest_local, pub pending, pub local_error, pub drive_error }` `[handoff.rs:SaveStatus]`
- `pub fn save_status(data: &Path, game: i64) -> Result<SaveStatus>` `[handoff.rs:save_status]`
- `pub(super) fn version_folders(library: &Library, data: &Path, game: i64, source: SaveSource) -> Result<Vec<PathBuf>>` `[handoff.rs:version_folders]`
- `pub(crate) fn retry_drive(library: &Library, data: &Path, game: i64, root: &Path) -> Result<()>` `[handoff.rs:retry_drive]`
- `pub(super) fn snapshot_local(library: &Library, data: &Path, game: i64, local: &Path, parents: Vec<String>) -> Result<SaveVersion>` `[handoff.rs:snapshot_local]`
- `pub(super) fn save_snapshot(library: &Library, data: &Path, game: i64, details: &GameDetails, root: &Path, parents: Option<Vec<String>>) -> Result<SaveVersion>` `[handoff.rs:save_snapshot]`
- `pub(crate) fn prepare_for_launch(library: &Library, data: &Path, game: i64, details: &GameDetails, choice: LaunchChoice) -> Result<PreparedSave>` `[handoff.rs:prepare_for_launch]`

## Invariants
- `version_folders` always resolves `canonical_game(game)` and appends `associated_ids(game)`, deduplicating `SaveSource::Sync` folders when Drive is configured `[handoff.rs:version_folders]`.
- Local versions live in `<data>/save-versions/<game>`; replication markers are `<folder>/<version.id>.written`, matched against the exact destination path string when provided `[handoff.rs:local_versions]`, `[handoff.rs:written_marker]`, `[handoff.rs:was_written]`.
- `retry_drive` enforces `library.ensure_game_idle(game)?`, copies pending versions globally oldest-first (via `list_save_versions_with_paths` sorting newest-first across all folders), and updates `drive_error` only when changed `[handoff.rs:retry_drive]`, `[handoff.rs:list_save_versions_with_paths]`.
- `save_snapshot` validates local and Drive directories are separate, defaults `parents` to `library.save_state(game)?.base` when `None`, preserves `drive_error` when recording a local snapshot error, and clears both `(None, None)` on local success before calling `retry_drive` `[handoff.rs:save_snapshot]`.
- `History` deduplicates by `version.id`, computes `heads` as versions unreferenced in any `lineage.parents`, checks completeness via Kahn-style topological count (rejecting missing parents and cycles), and checks ancestry with cycle-safe traversal `[handoff.rs:History::add]`, `[handoff.rs:History::heads]`, `[handoff.rs:History::complete]`, `[handoff.rs:History::descends_from]`.
- `prepare_for_launch` rejects `ShareLocal`/`ShareVersion` when Drive is unconfigured; skips `ContinueLocal`/`StartNew` `has_save` checks when Drive or `save_directory` is unconfigured; resets `record_save_base(None, None)` on `StartNew` when Drive and `save_directory` are configured; treats `fingerprint` errors as `has_save = true`; returns `Ready` for `Automatic` on `History::read` error when `has_save`; checks `history.heads() == seen_heads` on Drive-only history before folding unpublished local versions into `history` and checking `complete` `[handoff.rs:prepare_for_launch]`.
- Automatic restore runs only for a complete single-head history when `clean_base` holds (`fingerprint` matches `state.fingerprint` and `latest` descends from `state.base`) or when `!has_save && state.base.is_none() && version.has_lineage()` `[handoff.rs:prepare_for_launch]`.
- `SavePrompt.can_share` is `complete && (has_save || !versions.is_empty())` on the main prompt path, and hardcoded `false` in unconfigured-`save_directory`, `History::read`-error, and auto-restore-failure prompts (which also clear `heads`) `[handoff.rs:prepare_for_launch]`.

## Side Effects
- Reads/writes SQLite save state (`record_save_result`, `record_save_base`) and queries game/Drive/association metadata `[handoff.rs:save_status]`, `[handoff.rs:retry_drive]`, `[handoff.rs:snapshot_local]`, `[handoff.rs:save_snapshot]`, `[handoff.rs:prepare_for_launch]`.
- Creates `<data>/save-versions/<game>`, captures/restores ZIP archives (with backups in `backups(data, game)`), creates cloud folders (`drive::create_cloud_folder`), copies archives to Drive, writes `.written` markers, and triggers `drive::migrate_saves` `[handoff.rs:snapshot_local]`, `[handoff.rs:retry_drive]`, `[handoff.rs:prepare_for_launch]`.
- `save_snapshot` and `prepare_for_launch` invoke `retry_drive` discarding its `Err` result `[handoff.rs:save_snapshot]`, `[handoff.rs:prepare_for_launch]`.

## Verification
- Run: `cargo test --locked --workspace`
