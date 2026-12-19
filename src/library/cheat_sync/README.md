# src/library/cheat_sync

## Overview
Three-way JSON merge logic for synchronizing cheat library record bodies across devices. Computes merged field values, resolves deletion/timestamp rules, and collects unresolved field conflicts as deduplicated `(path, candidates)` pairs.

## Interface
- `pub(super) const CONFLICTS: &str = "conflicts"` `[merge.rs:CONFLICTS]`
- `pub(super) const DELETED: &str = "deleted"` `[merge.rs:DELETED]`
- `pub(super) fn merge(base: &Value, local: &Value, remote: &Value) -> Value` — three-way merge of JSON record bodies; emits optional `conflicts` array of `{"path": string, "candidates": Value[]}` `[merge.rs:merge]`
- Internal constants and helpers: `DELETED_AT`, `PURGED`, `TOUCHED`, `Pairs` (`BTreeSet<(String, String)>`), `take_conflicts`, `is_deleted`, `content`, `field` `[merge.rs:DELETED_AT]`, `[merge.rs:PURGED]`, `[merge.rs:TOUCHED]`, `[merge.rs:Pairs]`, `[merge.rs:take_conflicts]`, `[merge.rs:is_deleted]`, `[merge.rs:content]`, `[merge.rs:field]`

## Invariants
- When `local == remote` or `remote == base`, `field` returns `local.clone()`; else when `local == base`, it returns `remote.clone()` `[merge.rs:field]`.
- When both sides modify `/touched` differently, `field` selects the greater `as_str()` value (`local.as_str() >= remote.as_str()`) `[merge.rs:field]`.
- When both sides modify `/deleted_at` differently, two `i64` values yield `l.min(r)`; if only `local` is `i64`, `local` wins; otherwise `remote` wins `[merge.rs:field]`.
- Object merges iterate the `BTreeSet` union of `local` and `remote` keys, treat missing keys as `Value::Null` at `{path}/{key}`, and retain a key only if `!value.is_null()` or both objects contain it `[merge.rs:field]`.
- Array merges recurse element-by-element at `{path}/{i}` only when `local`, `remote`, and `base` are all arrays of equal length; otherwise whole-value conflict handling applies `[merge.rs:field]`.
- On conflicting non-object or mismatched-shape values, both `(path, local.to_string())` and `(path, remote.to_string())` are added to `found`, and the lexicographically smaller JSON string (`l <= r`) is kept as the field value `[merge.rs:field]`.
- When `!is_deleted(&merged)` after `field`, both `purged` and `deleted_at` are removed from the merged object `[merge.rs:merge]`.
- Pre-existing conflict pairs from `local_pairs.union(&remote_pairs)` are kept iff `!base_pairs.contains(pair)` or both sides carry the pair; newly detected pairs from `found` are merged in `[merge.rs:merge]`.
- If one side sets `deleted: true` while `!is_deleted(base)`, `!is_deleted(other)`, and `content(other) != content(base)`, `deleted` is removed from `merged` and both `("/deleted", "true")` and `("/deleted", "false")` are recorded `[merge.rs:merge]`.
- Conflict pairs are deduplicated via `BTreeSet<(String, String)>`, reparsed with `serde_json::from_str` (invalid JSON skipped), grouped in a `BTreeMap` by path, filtered to `candidates.len() > 1`, and written to `conflicts` only when non-empty and `merged` is a JSON object `[merge.rs:merge]`.
- `is_deleted` returns `false` if `deleted` is absent or non-boolean; `content` strips only `deleted` and `conflicts` `[merge.rs:is_deleted]`, `[merge.rs:content]`.
- `take_conflicts` unconditionally removes `conflicts` from any JSON object even when its value is not an array; pair extraction occurs only when `conflicts` is an array, missing/non-string `path` defaults to `""`, and non-array `candidates` yield no pairs `[merge.rs:take_conflicts]`.

## Side Effects
- Mutates the caller-supplied private accumulator `found: &mut Pairs` during recursive conflict collection; performs no I/O, filesystem, network, process, or global state mutations `[merge.rs:field]`.

## Verification
- Run: `cargo test --locked --workspace`
