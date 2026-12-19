# src/library/packages

## Overview
Runtime working-copy management, safe filesystem/ZIP input validation, and offline migration export/import for cheat resources and versions.

## Interface
- Runtime copies & local trust (`copies.rs`):
  - `pub struct RuntimeCopy` with `directory(&self) -> &Path`, `discard(self) -> Result<()>` `[copies.rs:RuntimeCopy]`, `[copies.rs:RuntimeCopy::directory]`, `[copies.rs:RuntimeCopy::discard]`
  - `pub struct CopyReview { pub metadata, pub entry, pub fingerprint, pub trusted, pub added, pub removed, pub modified }` `[copies.rs:CopyReview]`
  - `Library::inspect_originals(&self, resource: &str, version: &str) -> Result<bool>` `[copies.rs:Library::inspect_originals]`
  - `Library::create_runtime_copy(&self, resource: &str, version: &str) -> Result<RuntimeCopy>` `[copies.rs:Library::create_runtime_copy]`
  - `Library::review_copy(&self, copy: &RuntimeCopy) -> Result<CopyReview>` `[copies.rs:Library::review_copy]`
  - `Library::save_personal_version(&mut self, copy: &RuntimeCopy, reviewed: &str, new_dependencies: &[&str]) -> Result<String>` `[copies.rs:Library::save_personal_version]`
  - `Library::restore_parent_copy(&self, copy: &RuntimeCopy) -> Result<RuntimeCopy>` `[copies.rs:Library::restore_parent_copy]`
  - `Library::confirm_copy(&self, copy: &RuntimeCopy, reviewed: &str) -> Result<()>` `[copies.rs:Library::confirm_copy]`
  - `Library::revoke_trust(&self, fingerprint: &str) -> Result<()>` `[copies.rs:Library::revoke_trust]`
  - `Library::verified_entry(&self, copy: &RuntimeCopy) -> Result<PathBuf>` `[copies.rs:Library::verified_entry]`
- Input & archive validation (`input.rs`):
  - `pub(super) const LIMIT: u64 = 256 * 1024 * 1024` `[input.rs:LIMIT]`
  - `pub(super) fn check_path`, `check_files`, `check_tree`, `check_disk`, `read_disk`, `list`, `list_filtered`, `private_path`, `archive` `[input.rs:check_path]`, `[input.rs:check_files]`, `[input.rs:check_tree]`, `[input.rs:check_disk]`, `[input.rs:read_disk]`, `[input.rs:list]`, `[input.rs:list_filtered]`, `[input.rs:private_path]`, `[input.rs:archive]`
- Migration export/import (`migration.rs`):
  - `pub const INDEX: &str = "cheats-export.json"` `[migration.rs:INDEX]`
  - `pub enum ExportScope { Resource { resource: String }, Game { game: i64 }, Library }` `[migration.rs:ExportScope]`
  - `pub struct Exported`, `Migrated`, `MigratedResource`, `MigratedGame` `[migration.rs:Exported]`, `[migration.rs:Migrated]`, `[migration.rs:MigratedResource]`, `[migration.rs:MigratedGame]`
  - `Library::export_cheats(&self, scope: &ExportScope, out: &Path) -> Result<Exported>` `[migration.rs:Library::export_cheats]`
  - `Library::import_cheat_export(&mut self, dir: &Path, write: bool) -> Result<Migrated>` `[migration.rs:Library::import_cheat_export]`
  - `pub fn is_cheat_export(dir: &Path) -> bool` `[migration.rs:is_cheat_export]`

## Invariants
- Fingerprinting hashes single-file `Kind::Ct` as raw hash and other single-file entries as `"trainer:{hash}"` when `tree.len() == 1 && tree.contains_key(entry)`, and otherwise falls back to `"tree-v1:{digest}"` over JSON `(kind, entry, tree)` `[copies.rs:fingerprint]`.
- `RuntimeCopy::entry` unwraps `self.parent.data.entry_path`, assuming creation verified `entry_path` is `Some` `[copies.rs:RuntimeCopy::entry]`.
- `inspect_originals` requires valid `entry_path`, `entry_kind(entry)` being `Some`, passing `check_files`, and readable originals (it does not compare against resource `metadata.kind`); `create_runtime_copy` additionally enforces `entry_kind(entry) == Some(metadata.kind)` and rejects mismatched `imported_metadata.kind` `[copies.rs:Library::inspect_originals]`, `[copies.rs:Library::create_runtime_copy]`.
- `review_copy` marks `trusted` true only when `local_cheat_trust` contains the fingerprint and the entry exists in the snapshot tree; `confirm_copy` requires entry not removed and matching `reviewed` fingerprint `[copies.rs:Library::review_copy]`, `[copies.rs:Library::confirm_copy]`.
- `verified_entry` re-runs `review_copy` immediately before opening and rejects untrusted copies `[copies.rs:Library::verified_entry]`.
- `save_personal_version` strips previously included files matching `private_path`, requires matching `reviewed` fingerprint, valid non-private new dependencies with no duplicates, entry present, `check_files` passing, and sorted files differing from parent; records `parent_id = Some(copy.parent.id)` and `personal = true` `[copies.rs:Library::save_personal_version]`.
- `restore_parent_copy` requires `copy.parent.data.parent_id` to be `Some` `[copies.rs:Library::restore_parent_copy]`.
- `input.rs` enforces `LIMIT = 256 MiB` and `MAX_FILES = 4096`; `check_path` caps length at 1024 bytes, depth at 64 segments, forbids control/Windows-invalid characters, trailing spaces/dots, and Windows reserved device names (`CON`, `PRN`, `AUX`, `NUL`, `CONIN$`, `CONOUT$`, `COM`/`LPT` followed by a single char in `"0123456789¹²³"`) `[input.rs:LIMIT]`, `[input.rs:MAX_FILES]`, `[input.rs:check_path]`.
- `check_files` reserves uppercase `MANIFEST.JSON` and `README.MD`; `check_tree` enforces case-insensitive uniqueness and forbids file/directory prefix collisions `[input.rs:check_files]`, `[input.rs:check_tree]`.
- `check_disk` and `open_original` reject `FILE_ATTRIBUTE_REPARSE_POINT` on all ancestors/targets and require `nNumberOfLinks == 1` via `GetFileInformationByHandle` `[input.rs:check_disk]`, `[input.rs:open_original]`.
- `list` excludes `README.md` (ASCII case-insensitive); `private_path` filters logs, caches, credentials, secrets, machine/local settings, `.env`, `.env.*`, `.cache`, `.git`, `.ssh`, `*.log`, and `*.log.*` segments `[input.rs:list]`, `[input.rs:private_path]`.
- `archive` enforces `file.metadata()?.len() <= LIMIT`, `zip.len() <= MAX_FILES`, exact decompressed byte count matching header `size`, and rejects duplicate names, overlapping entries, header inconsistencies, symlinks, reparse points, invalid paths, non-zero-size directories, and sizes exceeding remaining budget `[input.rs:archive]`.
- All migration index structs enforce `#[serde(deny_unknown_fields)]`; `INDEX_LIMIT` is `64 MiB` and `COVER_LIMIT` is `32 MiB`; `read_index` enforces `schemaVersion == 1`, `format == "game-launcher-cheats-export"`, and scope in `{"resource", "game", "library"}` `[migration.rs:INDEX_LIMIT]`, `[migration.rs:COVER_LIMIT]`, `[migration.rs:read_index]`.
- `export_cheats` requires `!out.try_exists()?`, stages in a tempdir under `out.parent()`, exports only `deleted = 0` resources and shared defaults (`local = 0`), and omits notes identical to `data.instructions`/`data.features` `[migration.rs:Library::export_cheats]`, `[migration.rs:Library::collect_export]`, `[migration.rs:Library::export_versions]`.
- `import_cheat_export` runs in an `Immediate` SQLite transaction and commits only when `write == true`; never matches existing games by title alone (reports `same_title`), never restores deleted local resources, preserves existing defaults (`ON CONFLICT(entry_id, local) DO NOTHING`), and verifies packages on disk via `check_package` for newly imported versions with content (skipping already-present versions and deleted resources) `[migration.rs:Library::import_cheat_export]`, `[migration.rs:Importer::entry]`, `[migration.rs:Importer::resource]`, `[migration.rs:Importer::default]`, `[migration.rs:check_package]`.
- Favorite author imports insert with `ON CONFLICT(id) DO NOTHING`, require non-empty trimmed name and `rating <= 5`, so locally removed authors stay removed `[migration.rs:Importer::author]`.

## Side Effects
- Creates and deletes temporary runtime-copy directories prefixed `game-launcher-` under system temp (`create_runtime_copy`, `restore_parent_copy`, `RuntimeCopy::discard`) `[copies.rs:Library::create_runtime_copy]`, `[copies.rs:RuntimeCopy::discard]`.
- Reads/writes SQLite tables `local_cheat_trust`, `cheat_objects`, `cheat_versions`, `cheat_resources`, `cheat_timing`, `cheat_defaults`, `cheat_notes`, `cheat_authors`, `games`, `entry_revisions`, `entry_links`, and `entries_with_possible_shared_saves` `[copies.rs:Library::confirm_copy]`, `[copies.rs:Library::revoke_trust]`, `[copies.rs:Library::save_personal_version]`, `[migration.rs:Importer::entry]`, `[migration.rs:Importer::version]`, `[migration.rs:Importer::author]`.
- Opens handles with `FILE_FLAG_OPEN_REPARSE_POINT`, invokes Win32 `GetFileInformationByHandle`, traverses directories, and reads files and ZIP archives `[input.rs:open_original]`, `[input.rs:read_disk]`, `[input.rs:list_filtered]`, `[input.rs:archive]`.
- Stages and renames export directories containing `games/<entry_id>.cover`, per-version package directories, `README.md`, and `cheats-export.json` `[migration.rs:Library::export_cheats]`.

## Verification
- Run: `cargo test --locked --workspace`
