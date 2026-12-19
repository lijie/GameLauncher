//! SQLite v20 single-source-of-truth storage and Google Drive dual-stream immutable revision sync
//! for game guides.
//!
//! No global `log::*` calls live in this module: `desktop-native` logs the returned structured
//! counts and warnings via `crate::logs`.

use super::Library;
use super::sync::{Revision, publish, valid_id};
use crate::guide::{
    EventStatus, Guide, GuideError, GuideImportMode, GuideImportReport, GuideKind, GuideProgress,
    GuideView, MAX_FILE_BYTES, NodeStatus, ProgressReconciliation, SCHEMA_VERSION,
    build_guide_view, complete_node, parse_and_validate, project_summary, reconcile_progress,
    reset_progress, set_event_status, set_zero_event_node_status,
};
use crate::session::unix_ms;
use anyhow::{Context, Result, ensure};
use rusqlite::{Connection, OptionalExtension, Transaction, TransactionBehavior, params};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};

const GUIDES_DIRECTORY: &str = "game-launcher-guides-v1";
const PROGRESS_DIRECTORY: &str = "game-launcher-guide-progress-v1";
const GUIDE_ENVELOPE_LIMIT: u64 = (MAX_FILE_BYTES as u64) + 65_536;
const PROGRESS_ENVELOPE_LIMIT: u64 = 2 * 1024 * 1024;

#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize)]
pub struct GuideSync {
    pub published_guides: usize,
    pub received_guides: usize,
    pub published_progress: usize,
    pub received_progress: usize,
    pub skipped_corrupt: usize,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
pub enum GuideChange {
    SetEvent {
        event_id: String,
        status: EventStatus,
    },
    CompleteNode {
        node_id: String,
    },
    SetZeroEventNodeStatus {
        node_id: String,
        status: NodeStatus,
    },
    ResetProgress,
    Delete,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct GuideEnvelope {
    schema_version: u32,
    deleted: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    guide: Option<serde_json::Value>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct ProgressEnvelope {
    schema_version: u32,
    reset_epoch: u64,
    progress: GuideProgress,
}

struct GuideRow {
    guide_kind: String,
    title: String,
    total_nodes: u32,
    completed_nodes: u32,
    guide_rev: i64,
    guide_change_id: String,
    progress_rev: i64,
    progress_change_id: String,
    reset_epoch: u64,
    deleted: bool,
    guide_json: Option<String>,
    progress_json: Option<String>,
}

impl GuideRow {
    fn is_active(&self) -> bool {
        !self.deleted && self.guide_rev > 0 && self.guide_json.is_some()
    }
}

struct StreamScan {
    candidates: BTreeMap<String, Vec<(Revision, PathBuf)>>,
    max_seen_rev: BTreeMap<String, i64>,
}

/// Version 20: add `guide_summaries` and `guide_payloads` without touching `entry_revisions`
/// (which may not exist yet on an upgrade from an older database before `sync::migrate` runs).
pub(super) fn migrate(connection: &Connection) -> Result<()> {
    connection.execute_batch(
        "CREATE TABLE IF NOT EXISTS guide_summaries (
             entry_id TEXT PRIMARY KEY NOT NULL,
             guide_kind TEXT NOT NULL,
             title TEXT NOT NULL,
             total_nodes INTEGER NOT NULL,
             completed_nodes INTEGER NOT NULL,
             guide_rev INTEGER NOT NULL,
             guide_change_id TEXT NOT NULL,
             progress_rev INTEGER NOT NULL,
             progress_change_id TEXT NOT NULL,
             reset_epoch INTEGER NOT NULL DEFAULT 0,
             updated_unix_ms INTEGER NOT NULL,
             deleted INTEGER NOT NULL DEFAULT 0
         );
         CREATE TABLE IF NOT EXISTS guide_payloads (
             entry_id TEXT PRIMARY KEY NOT NULL REFERENCES guide_summaries(entry_id) ON DELETE CASCADE,
             guide_json TEXT,
             progress_json TEXT
         );
         PRAGMA user_version = 20;",
    )?;
    Ok(())
}

impl Library {
    pub fn import_guide(
        &mut self,
        game_id: i64,
        bytes: &[u8],
        mode: GuideImportMode,
        dry_run: bool,
    ) -> Result<GuideImportReport, GuideError> {
        let (new_guide, report) =
            parse_and_validate(bytes).map_err(GuideError::Validation)?;
        let summary = report
            .summary
            .ok_or_else(|| GuideError::InvalidOperation("missing validation summary".to_owned()))?;
        let new_guide_json = serde_json::to_string(&new_guide)
            .map_err(|e| GuideError::InvalidOperation(format!("failed to serialize guide: {e}")))?;

        let tx = self
            .0
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(db_err)?;
        let entry_id = resolve_game_entry_id(&tx, game_id)?;
        let existing = load_guide_row(&tx, &entry_id).map_err(db_err)?;

        let (old_active, old_progress) = match &existing {
            Some(row) if row.is_active() => {
                let raw = row.guide_json.as_deref().unwrap();
                let old_guide: Guide = serde_json::from_str(raw)
                    .map_err(|e| GuideError::InvalidOperation(format!("stored guide JSON corrupt: {e}")))?;
                let progress = parse_optional_progress(row.progress_json.as_deref())?;
                (Some(old_guide), progress)
            }
            Some(row) if row.guide_rev == 0 => {
                let progress = parse_optional_progress(row.progress_json.as_deref())?;
                (None, progress)
            }
            _ => (None, GuideProgress::default()),
        };

        let reconciliation = match &old_active {
            Some(old) => reconcile_progress(old, &old_progress, &new_guide),
            None => ProgressReconciliation {
                matched_nodes: 0,
                added_nodes: new_guide
                    .walkthrough
                    .as_ref()
                    .map_or(0, |wt| wt.nodes.len()),
                removed_completed_nodes: 0,
                removed_completed_events: 0,
                removed_completed_node_ids: Vec::new(),
                removed_completed_event_ids: Vec::new(),
                kind_changed: false,
            },
        };

        if mode == GuideImportMode::Safe && reconciliation.has_progress_loss() {
            return Err(GuideError::ProgressLossBlocked(reconciliation));
        }

        let had_active = old_active.is_some();
        let old_was_deleted = existing.as_ref().is_some_and(|r| r.deleted && r.guide_rev > 0);
        let reset_epoch_bump = mode == GuideImportMode::ResetProgress
            || old_was_deleted
            || reconciliation.kind_changed;
        let progress_reset = had_active
            && (mode == GuideImportMode::ResetProgress || reconciliation.kind_changed);

        if dry_run {
            return Ok(GuideImportReport {
                ok: true,
                dry_run: true,
                mode,
                summary,
                reconciliation,
                progress_reset,
            });
        }

        let prev_guide_rev = existing.as_ref().map_or(0, |r| r.guide_rev);
        let next_guide_rev = prev_guide_rev + 1;
        let next_guide_change_id = new_change_id()?;

        let (
            next_reset_epoch,
            next_progress_rev,
            next_progress_change_id,
            next_progress_json,
            effective_progress,
        ) = if reset_epoch_bump {
            let empty = GuideProgress::default();
            let empty_json = serde_json::to_string(&empty).map_err(|e| {
                GuideError::InvalidOperation(format!("failed to serialize progress: {e}"))
            })?;
            (
                existing.as_ref().map_or(0, |r| r.reset_epoch) + 1,
                existing.as_ref().map_or(0, |r| r.progress_rev) + 1,
                new_change_id()?,
                Some(empty_json),
                empty,
            )
        } else if let Some(row) = existing {
            (
                row.reset_epoch,
                row.progress_rev,
                row.progress_change_id,
                row.progress_json,
                old_progress,
            )
        } else {
            (0, 0, String::new(), None, GuideProgress::default())
        };

        let (total_nodes, completed_nodes) = project_summary(&new_guide, &effective_progress);
        let now = unix_ms().map_err(|e| GuideError::InvalidOperation(e.to_string()))?;
        let kind_str = guide_kind_str(new_guide.guide_kind);

        upsert_guide_row(
            &tx,
            &entry_id,
            kind_str,
            &new_guide.meta.title,
            total_nodes,
            completed_nodes,
            next_guide_rev,
            &next_guide_change_id,
            next_progress_rev,
            &next_progress_change_id,
            next_reset_epoch,
            now,
            false,
            Some(new_guide_json.as_str()),
            next_progress_json.as_deref(),
        )
        .map_err(db_err)?;
        tx.commit().map_err(db_err)?;

        Ok(GuideImportReport {
            ok: true,
            dry_run: false,
            mode,
            summary,
            reconciliation,
            progress_reset,
        })
    }

    pub fn export_guide(&self, game_id: i64) -> Result<Option<String>> {
        let entry_id = resolve_game_entry_id_conn(&self.0, game_id)?;
        let Some(row) = load_guide_row(&self.0, &entry_id)? else {
            return Ok(None);
        };
        if !row.is_active() {
            return Ok(None);
        }
        Ok(row.guide_json)
    }

    pub fn read_guide_view(&self, game_id: i64) -> Result<Option<GuideView>> {
        let entry_id = resolve_game_entry_id_conn(&self.0, game_id)?;
        let Some(row) = load_guide_row(&self.0, &entry_id)? else {
            return Ok(None);
        };
        if !row.is_active() {
            return Ok(None);
        }
        let guide: Guide = serde_json::from_str(row.guide_json.as_deref().unwrap())
            .context("stored guide JSON is corrupt")?;
        let progress = parse_optional_progress(row.progress_json.as_deref())
            .map_err(|e| anyhow::anyhow!("{e}"))?;
        Ok(Some(build_guide_view(&guide, &progress)))
    }

    pub fn guide_change(
        &mut self,
        game_id: i64,
        change: GuideChange,
    ) -> Result<Option<GuideView>, GuideError> {
        let tx = self
            .0
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(db_err)?;
        let entry_id = resolve_game_entry_id(&tx, game_id)?;
        let Some(row) = load_guide_row(&tx, &entry_id).map_err(db_err)? else {
            return Err(GuideError::StaleGuide("当前游戏没有有效攻略".to_owned()));
        };
        if !row.is_active() {
            return Err(GuideError::StaleGuide("当前游戏攻略已被删除".to_owned()));
        }

        let now = unix_ms().map_err(|e| GuideError::InvalidOperation(e.to_string()))?;

        if matches!(change, GuideChange::Delete) {
            let next_guide_rev = row.guide_rev + 1;
            let next_guide_change_id = new_change_id()?;
            tx.execute(
                "UPDATE guide_summaries
                 SET guide_kind = '', title = '', total_nodes = 0, completed_nodes = 0,
                     guide_rev = ?2, guide_change_id = ?3, updated_unix_ms = ?4, deleted = 1
                 WHERE entry_id = ?1",
                params![entry_id, next_guide_rev, next_guide_change_id, now],
            )
            .map_err(db_err)?;
            tx.execute(
                "INSERT INTO guide_payloads (entry_id, guide_json, progress_json)
                 VALUES (?1, NULL, NULL)
                 ON CONFLICT(entry_id) DO UPDATE SET guide_json = NULL, progress_json = NULL",
                params![entry_id],
            )
            .map_err(db_err)?;
            tx.commit().map_err(db_err)?;
            return Ok(None);
        }

        let guide: Guide = serde_json::from_str(row.guide_json.as_deref().unwrap())
            .map_err(|e| GuideError::InvalidOperation(format!("stored guide JSON corrupt: {e}")))?;
        let mut progress = parse_optional_progress(row.progress_json.as_deref())?;
        let mut next_reset_epoch = row.reset_epoch;

        match change {
            GuideChange::SetEvent { event_id, status } => {
                set_event_status(&guide, &mut progress, &event_id, status)?;
            }
            GuideChange::CompleteNode { node_id } => {
                complete_node(&guide, &mut progress, &node_id)?;
            }
            GuideChange::SetZeroEventNodeStatus { node_id, status } => {
                set_zero_event_node_status(&guide, &mut progress, &node_id, status)?;
            }
            GuideChange::ResetProgress => {
                if guide.guide_kind == GuideKind::Reference {
                    return Err(GuideError::InvalidOperation(
                        "参考攻略没有进度可重置".to_owned(),
                    ));
                }
                reset_progress(&mut progress);
                next_reset_epoch += 1;
            }
            GuideChange::Delete => unreachable!(),
        }

        let next_progress_rev = row.progress_rev + 1;
        let next_progress_change_id = new_change_id()?;
        let progress_json = serde_json::to_string(&progress).map_err(|e| {
            GuideError::InvalidOperation(format!("failed to serialize progress: {e}"))
        })?;
        let (total_nodes, completed_nodes) = project_summary(&guide, &progress);

        tx.execute(
            "UPDATE guide_summaries
             SET total_nodes = ?2, completed_nodes = ?3,
                 progress_rev = ?4, progress_change_id = ?5,
                 reset_epoch = ?6, updated_unix_ms = ?7
             WHERE entry_id = ?1",
            params![
                entry_id,
                total_nodes,
                completed_nodes,
                next_progress_rev,
                next_progress_change_id,
                next_reset_epoch,
                now
            ],
        )
        .map_err(db_err)?;
        tx.execute(
            "INSERT INTO guide_payloads (entry_id, guide_json, progress_json)
             VALUES (?1, ?2, ?3)
             ON CONFLICT(entry_id) DO UPDATE SET progress_json = excluded.progress_json",
            params![entry_id, row.guide_json, progress_json],
        )
        .map_err(db_err)?;
        tx.commit().map_err(db_err)?;

        Ok(Some(build_guide_view(&guide, &progress)))
    }

    pub fn sync_guides(&mut self, shared_folder: &Path) -> Result<GuideSync> {
        ensure!(shared_folder.is_dir(), "无法访问游戏库同步目录");
        let guides_dir = shared_folder.join(GUIDES_DIRECTORY);
        let progress_dir = shared_folder.join(PROGRESS_DIRECTORY);
        fs::create_dir_all(&guides_dir)?;
        fs::create_dir_all(&progress_dir)?;

        let (canonical_of, canonical_ids) = load_canonical_entry_map(&self.0)?;
        let guide_scan = scan_stream(&guides_dir, &canonical_of)?;
        let progress_scan = scan_stream(&progress_dir, &canonical_of)?;

        let mut report = GuideSync::default();
        let mut supersede_progress_entries: BTreeSet<String> = BTreeSet::new();

        // 1. Pull guides stream (never writes progress stream columns or payloads).
        for (target_entry_id, cands) in &guide_scan.candidates {
            let local_key = load_guide_rev(&self.0, target_entry_id)?;
            for (rev, path) in cands {
                if let Some((local_rev, ref local_cid)) = local_key
                    && local_rev > 0
                    && (rev.number, rev.change_id.as_str()) <= (local_rev, local_cid.as_str())
                {
                    break;
                }
                match read_guide_envelope(path) {
                    Ok((deleted, guide_opt)) => {
                        let applied = self.apply_incoming_guide(
                            target_entry_id,
                            rev,
                            deleted,
                            guide_opt.as_ref(),
                        )?;
                        if applied {
                            report.received_guides += 1;
                        }
                        break;
                    }
                    Err(_) => {
                        report.skipped_corrupt += 1;
                        report.warnings.push(format!(
                            "跳过损坏的攻略修订 {target_entry_id} (rev {})",
                            rev.number
                        ));
                    }
                }
            }
        }

        // 2. Pull progress stream (never writes guide stream columns or payloads).
        for (target_entry_id, cands) in &progress_scan.candidates {
            let local_key = load_progress_key(&self.0, target_entry_id)?;
            for (rev, path) in cands {
                if let Some((_local_epoch, local_rev, ref local_cid)) = local_key
                    && local_rev > 0
                    && (rev.number, rev.change_id.as_str()) <= (local_rev, local_cid.as_str())
                {
                    break;
                }
                match read_progress_envelope(path) {
                    Ok(env) => {
                        match self.apply_incoming_progress(target_entry_id, rev, env)? {
                            ProgressApply::Applied => report.received_progress += 1,
                            ProgressApply::SupersedeLowerEpoch => {
                                supersede_progress_entries.insert(target_entry_id.clone());
                            }
                            ProgressApply::Ignored => {}
                        }
                        break;
                    }
                    Err(_) => {
                        report.skipped_corrupt += 1;
                        report.warnings.push(format!(
                            "跳过损坏的攻略进度修订 {target_entry_id} (rev {})",
                            rev.number
                        ));
                    }
                }
            }
        }

        // 3. Publish guides stream for canonical entries missing their current file.
        for entry_id in &canonical_ids {
            let Some(row) = load_guide_row(&self.0, entry_id)? else {
                continue;
            };
            if row.guide_rev <= 0 {
                continue;
            }
            let current_rev = Revision {
                number: row.guide_rev,
                change_id: row.guide_change_id.clone(),
            };
            let current_path = guides_dir.join(current_rev.filename(entry_id));
            let exists = match current_path.try_exists() {
                Ok(exists) => exists,
                Err(_) => {
                    report.warnings.push(format!(
                        "无法检查攻略修订状态 {entry_id} (rev {})",
                        row.guide_rev
                    ));
                    continue;
                }
            };
            if exists {
                continue;
            }

            let max_seen = guide_scan.max_seen_rev.get(entry_id).copied().unwrap_or(0);
            let publish_rev = if max_seen >= row.guide_rev {
                match self.bump_guide_rev(entry_id, &row.guide_rev, &row.guide_change_id, max_seen + 1) {
                    Ok(Some(rev)) => rev,
                    Ok(None) => continue,
                    Err(_) => {
                        report.warnings.push(format!("无法推进攻略修订号 {entry_id}"));
                        continue;
                    }
                }
            } else {
                current_rev
            };

            let envelope = if row.deleted {
                GuideEnvelope {
                    schema_version: SCHEMA_VERSION,
                    deleted: true,
                    guide: None,
                }
            } else {
                let Some(raw) = row.guide_json.as_deref() else {
                    continue;
                };
                let guide_value: serde_json::Value = match serde_json::from_str(raw) {
                    Ok(v) => v,
                    Err(_) => {
                        report
                            .warnings
                            .push(format!("无法序列化本地攻略 {entry_id}"));
                        continue;
                    }
                };
                GuideEnvelope {
                    schema_version: SCHEMA_VERSION,
                    deleted: false,
                    guide: Some(guide_value),
                }
            };

            let target_path = guides_dir.join(publish_rev.filename(entry_id));
            match publish(&target_path, &envelope) {
                Ok(true) => report.published_guides += 1,
                Ok(false) => {}
                Err(_) => report.warnings.push(format!(
                    "无法发布攻略修订 {entry_id} (rev {})",
                    publish_rev.number
                )),
            }
        }

        // 4. Publish progress stream for canonical entries missing their current file
        //    (or needing to supersede a lower-epoch remote file that had a higher rev).
        for entry_id in &canonical_ids {
            let Some(row) = load_guide_row(&self.0, entry_id)? else {
                continue;
            };
            if row.progress_rev <= 0 {
                continue;
            }
            let Some(progress_raw) = row.progress_json.as_deref() else {
                continue;
            };
            let current_rev = Revision {
                number: row.progress_rev,
                change_id: row.progress_change_id.clone(),
            };
            let current_path = progress_dir.join(current_rev.filename(entry_id));
            let force_supersede = supersede_progress_entries.contains(entry_id);
            if !force_supersede {
                match current_path.try_exists() {
                    Ok(true) => continue,
                    Ok(false) => {}
                    Err(_) => {
                        report.warnings.push(format!(
                            "无法检查攻略进度修订状态 {entry_id} (rev {})",
                            row.progress_rev
                        ));
                        continue;
                    }
                }
            }

            let max_seen = progress_scan.max_seen_rev.get(entry_id).copied().unwrap_or(0);
            let publish_rev = if max_seen >= row.progress_rev || force_supersede {
                let target_num = std::cmp::max(row.progress_rev, max_seen) + 1;
                match self.bump_progress_rev(
                    entry_id,
                    row.reset_epoch,
                    row.progress_rev,
                    &row.progress_change_id,
                    target_num,
                ) {
                    Ok(Some(rev)) => rev,
                    Ok(None) => continue,
                    Err(_) => {
                        report
                            .warnings
                            .push(format!("无法推进攻略进度修订号 {entry_id}"));
                        continue;
                    }
                }
            } else {
                current_rev
            };

            let progress: GuideProgress = match serde_json::from_str(progress_raw) {
                Ok(p) => p,
                Err(_) => {
                    report
                        .warnings
                        .push(format!("无法序列化本地攻略进度 {entry_id}"));
                    continue;
                }
            };
            let envelope = ProgressEnvelope {
                schema_version: SCHEMA_VERSION,
                reset_epoch: row.reset_epoch,
                progress,
            };
            let target_path = progress_dir.join(publish_rev.filename(entry_id));
            match publish(&target_path, &envelope) {
                Ok(true) => report.published_progress += 1,
                Ok(false) => {}
                Err(_) => report.warnings.push(format!(
                    "无法发布攻略进度修订 {entry_id} (rev {})",
                    publish_rev.number
                )),
            }
        }

        Ok(report)
    }

    fn apply_incoming_guide(
        &mut self,
        entry_id: &str,
        rev: &Revision,
        deleted: bool,
        guide_opt: Option<&(Guide, String)>,
    ) -> Result<bool> {
        let tx = self
            .0
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let existing = load_guide_row(&tx, entry_id)?;
        if let Some(ref row) = existing
            && row.guide_rev > 0
            && (rev.number, rev.change_id.as_str()) <= (row.guide_rev, row.guide_change_id.as_str())
        {
            return Ok(false);
        }

        let now = unix_ms()?;
        let (
            guide_kind,
            title,
            total_nodes,
            completed_nodes,
            guide_json_opt,
        ) = if deleted {
            ("", "", 0u32, 0u32, None)
        } else {
            let (guide, canonical_json) = guide_opt.context("missing parsed guide payload")?;
            let progress = existing
                .as_ref()
                .and_then(|r| r.progress_json.as_deref())
                .and_then(|raw| serde_json::from_str::<GuideProgress>(raw).ok())
                .unwrap_or_default();
            let (total, completed) = project_summary(guide, &progress);
            (
                guide_kind_str(guide.guide_kind),
                guide.meta.title.as_str(),
                total,
                completed,
                Some(canonical_json.as_str()),
            )
        };

        let (progress_rev, progress_change_id, reset_epoch) = match &existing {
            Some(row) => (row.progress_rev, row.progress_change_id.as_str(), row.reset_epoch),
            None => (0, "", 0),
        };

        // Strictly preserve progress_json and progress_* revision columns.
        tx.execute(
            "INSERT INTO guide_summaries (
                 entry_id, guide_kind, title, total_nodes, completed_nodes,
                 guide_rev, guide_change_id, progress_rev, progress_change_id,
                 reset_epoch, updated_unix_ms, deleted
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)
             ON CONFLICT(entry_id) DO UPDATE SET
                 guide_kind = excluded.guide_kind,
                 title = excluded.title,
                 total_nodes = excluded.total_nodes,
                 completed_nodes = excluded.completed_nodes,
                 guide_rev = excluded.guide_rev,
                 guide_change_id = excluded.guide_change_id,
                 updated_unix_ms = excluded.updated_unix_ms,
                 deleted = excluded.deleted",
            params![
                entry_id,
                guide_kind,
                title,
                total_nodes,
                completed_nodes,
                rev.number,
                rev.change_id,
                progress_rev,
                progress_change_id,
                reset_epoch,
                now,
                i32::from(deleted),
            ],
        )?;
        tx.execute(
            "INSERT INTO guide_payloads (entry_id, guide_json, progress_json)
             VALUES (?1, ?2, NULL)
             ON CONFLICT(entry_id) DO UPDATE SET guide_json = excluded.guide_json",
            params![entry_id, guide_json_opt],
        )?;
        tx.commit()?;
        Ok(true)
    }

    fn apply_incoming_progress(
        &mut self,
        entry_id: &str,
        rev: &Revision,
        env: ProgressEnvelope,
    ) -> Result<ProgressApply> {
        let tx = self
            .0
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let existing = load_guide_row(&tx, entry_id)?;

        if let Some(ref row) = existing {
            let incoming_key = (env.reset_epoch, rev.number, rev.change_id.as_str());
            let local_key = (row.reset_epoch, row.progress_rev, row.progress_change_id.as_str());
            if row.progress_rev > 0 && incoming_key <= local_key {
                if env.reset_epoch < row.reset_epoch && rev.number >= row.progress_rev {
                    return Ok(ProgressApply::SupersedeLowerEpoch);
                }
                return Ok(ProgressApply::Ignored);
            }
        }

        let now = unix_ms()?;
        let progress_json = serde_json::to_string(&env.progress)?;

        // Read-time projection against the current active guide without mutating guide columns.
        let (total_nodes, completed_nodes) = match &existing {
            Some(row) if row.is_active() => {
                if let Some(raw) = row.guide_json.as_deref() {
                    if let Ok(guide) = serde_json::from_str::<Guide>(raw) {
                        project_summary(&guide, &env.progress)
                    } else {
                        (0, 0)
                    }
                } else {
                    (0, 0)
                }
            }
            _ => (0, 0),
        };

        tx.execute(
            "INSERT INTO guide_summaries (
                 entry_id, guide_kind, title, total_nodes, completed_nodes,
                 guide_rev, guide_change_id, progress_rev, progress_change_id,
                 reset_epoch, updated_unix_ms, deleted
             ) VALUES (?1, '', '', 0, 0, 0, '', ?2, ?3, ?4, ?5, 1)
             ON CONFLICT(entry_id) DO UPDATE SET
                 total_nodes = ?6,
                 completed_nodes = ?7,
                 progress_rev = excluded.progress_rev,
                 progress_change_id = excluded.progress_change_id,
                 reset_epoch = excluded.reset_epoch,
                 updated_unix_ms = excluded.updated_unix_ms",
            params![
                entry_id,
                rev.number,
                rev.change_id,
                env.reset_epoch,
                now,
                total_nodes,
                completed_nodes,
            ],
        )?;
        tx.execute(
            "INSERT INTO guide_payloads (entry_id, guide_json, progress_json)
             VALUES (?1, NULL, ?2)
             ON CONFLICT(entry_id) DO UPDATE SET progress_json = excluded.progress_json",
            params![entry_id, progress_json],
        )?;
        tx.commit()?;
        Ok(ProgressApply::Applied)
    }

    fn bump_guide_rev(
        &mut self,
        entry_id: &str,
        expected_rev: &i64,
        expected_change_id: &str,
        new_rev: i64,
    ) -> Result<Option<Revision>> {
        let new_cid = new_change_id().map_err(|e| anyhow::anyhow!("{e}"))?;
        let tx = self
            .0
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let updated = tx.execute(
            "UPDATE guide_summaries
             SET guide_rev = ?2, guide_change_id = ?3
             WHERE entry_id = ?1 AND guide_rev = ?4 AND guide_change_id = ?5",
            params![entry_id, new_rev, new_cid, expected_rev, expected_change_id],
        )?;
        tx.commit()?;
        Ok((updated == 1).then_some(Revision {
            number: new_rev,
            change_id: new_cid,
        }))
    }

    fn bump_progress_rev(
        &mut self,
        entry_id: &str,
        expected_epoch: u64,
        expected_rev: i64,
        expected_change_id: &str,
        new_rev: i64,
    ) -> Result<Option<Revision>> {
        let new_cid = new_change_id().map_err(|e| anyhow::anyhow!("{e}"))?;
        let tx = self
            .0
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let updated = tx.execute(
            "UPDATE guide_summaries
             SET progress_rev = ?2, progress_change_id = ?3
             WHERE entry_id = ?1 AND reset_epoch = ?4 AND progress_rev = ?5 AND progress_change_id = ?6",
            params![
                entry_id,
                new_rev,
                new_cid,
                expected_epoch,
                expected_rev,
                expected_change_id
            ],
        )?;
        tx.commit()?;
        Ok((updated == 1).then_some(Revision {
            number: new_rev,
            change_id: new_cid,
        }))
    }
}

enum ProgressApply {
    Applied,
    SupersedeLowerEpoch,
    Ignored,
}

/// Pure SQL migration helper called inside `Library::associate_entries`'s transaction.
pub(super) fn migrate_guides_on_associate(
    tx: &Transaction<'_>,
    source_entry_id: &str,
    target_entry_id: &str,
) -> Result<()> {
    let source = load_guide_row(tx, source_entry_id)?;
    let target = load_guide_row(tx, target_entry_id)?;

    let source_active = source.as_ref().is_some_and(GuideRow::is_active);
    let target_active = target.as_ref().is_some_and(GuideRow::is_active);

    if !target_active && source_active {
        let src = source.unwrap();
        let now = unix_ms()?;
        let (guide_rev, guide_change_id, progress_rev, progress_change_id, reset_epoch, progress_json) =
            if let Some(tgt) = target {
                let next_guide_rev = std::cmp::max(tgt.guide_rev, src.guide_rev) + 1;
                let next_guide_cid = new_change_id().map_err(|e| anyhow::anyhow!("{e}"))?;
                let next_epoch = std::cmp::max(tgt.reset_epoch, src.reset_epoch) + 1;
                let next_prog_rev = std::cmp::max(tgt.progress_rev, src.progress_rev) + 1;
                let next_prog_cid = new_change_id().map_err(|e| anyhow::anyhow!("{e}"))?;
                let prog_json = match src.progress_json {
                    Some(j) => Some(j),
                    None => Some(serde_json::to_string(&GuideProgress::default())?),
                };
                (
                    next_guide_rev,
                    next_guide_cid,
                    next_prog_rev,
                    next_prog_cid,
                    next_epoch,
                    prog_json,
                )
            } else {
                (
                    src.guide_rev,
                    src.guide_change_id,
                    src.progress_rev,
                    src.progress_change_id,
                    src.reset_epoch,
                    src.progress_json,
                )
            };

        upsert_guide_row(
            tx,
            target_entry_id,
            &src.guide_kind,
            &src.title,
            src.total_nodes,
            src.completed_nodes,
            guide_rev,
            &guide_change_id,
            progress_rev,
            &progress_change_id,
            reset_epoch,
            now,
            false,
            src.guide_json.as_deref(),
            progress_json.as_deref(),
        )?;
    }

    // Delete source locally without publishing a cloud tombstone for source.
    tx.execute(
        "DELETE FROM guide_summaries WHERE entry_id = ?1",
        params![source_entry_id],
    )?;
    Ok(())
}

// ---------------------------------------------------------------------------
// Internal helpers
// ---------------------------------------------------------------------------

fn guide_kind_str(kind: GuideKind) -> &'static str {
    match kind {
        GuideKind::Walkthrough => "walkthrough",
        GuideKind::Reference => "reference",
    }
}

fn db_err<E: std::fmt::Display>(error: E) -> GuideError {
    GuideError::InvalidOperation(format!("database error: {error}"))
}

fn new_change_id() -> Result<String, GuideError> {
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes)
        .map_err(|e| GuideError::InvalidOperation(format!("failed to generate change id: {e}")))?;
    let mut out = String::with_capacity(32);
    for b in bytes {
        use std::fmt::Write;
        let _ = write!(&mut out, "{b:02x}");
    }
    debug_assert!(valid_id(&out));
    Ok(out)
}

fn parse_optional_progress(raw: Option<&str>) -> Result<GuideProgress, GuideError> {
    match raw {
        None => Ok(GuideProgress::default()),
        Some(text) => serde_json::from_str(text).map_err(|e| {
            GuideError::InvalidOperation(format!("stored progress JSON corrupt: {e}"))
        }),
    }
}

fn resolve_game_entry_id(tx: &Transaction<'_>, game_id: i64) -> Result<String, GuideError> {
    resolve_game_entry_id_conn(tx, game_id).map_err(|e| GuideError::InvalidOperation(e.to_string()))
}

fn resolve_game_entry_id_conn(conn: &Connection, game_id: i64) -> Result<String> {
    let exists: bool = conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM games WHERE id = ?1)",
        [game_id],
        |r| r.get(0),
    )?;
    ensure!(exists, "找不到游戏条目 {game_id}");
    let is_merged_source: bool = conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM entry_links WHERE source_id = ?1)",
        [game_id],
        |r| r.get(0),
    )?;
    ensure!(
        !is_merged_source,
        "游戏条目 {game_id} 已合并到其他条目，请使用目标条目 ID"
    );
    conn.query_row(
        "SELECT entry_id FROM entry_revisions WHERE game_id = ?1",
        [game_id],
        |r| r.get(0),
    )
    .with_context(|| format!("找不到游戏条目 {game_id} 的同步 ID"))
}

fn load_guide_row(conn: &Connection, entry_id: &str) -> Result<Option<GuideRow>> {
    let row = conn
        .query_row(
            "SELECT s.guide_kind, s.title, s.total_nodes, s.completed_nodes,
                    s.guide_rev, s.guide_change_id, s.progress_rev, s.progress_change_id,
                    s.reset_epoch, s.deleted, p.guide_json, p.progress_json
             FROM guide_summaries s
             LEFT JOIN guide_payloads p ON p.entry_id = s.entry_id
             WHERE s.entry_id = ?1",
            [entry_id],
            |r| {
                Ok(GuideRow {
                    guide_kind: r.get(0)?,
                    title: r.get(1)?,
                    total_nodes: r.get(2)?,
                    completed_nodes: r.get(3)?,
                    guide_rev: r.get(4)?,
                    guide_change_id: r.get(5)?,
                    progress_rev: r.get(6)?,
                    progress_change_id: r.get(7)?,
                    reset_epoch: r.get(8)?,
                    deleted: r.get::<_, i32>(9)? != 0,
                    guide_json: r.get(10)?,
                    progress_json: r.get(11)?,
                })
            },
        )
        .optional()?;
    Ok(row)
}

fn load_guide_rev(conn: &Connection, entry_id: &str) -> Result<Option<(i64, String)>> {
    Ok(conn
        .query_row(
            "SELECT guide_rev, guide_change_id FROM guide_summaries WHERE entry_id = ?1",
            [entry_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?)
}

fn load_progress_key(conn: &Connection, entry_id: &str) -> Result<Option<(u64, i64, String)>> {
    Ok(conn
        .query_row(
            "SELECT reset_epoch, progress_rev, progress_change_id FROM guide_summaries WHERE entry_id = ?1",
            [entry_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()?)
}

#[allow(clippy::too_many_arguments)]
fn upsert_guide_row(
    tx: &Transaction<'_>,
    entry_id: &str,
    guide_kind: &str,
    title: &str,
    total_nodes: u32,
    completed_nodes: u32,
    guide_rev: i64,
    guide_change_id: &str,
    progress_rev: i64,
    progress_change_id: &str,
    reset_epoch: u64,
    updated_unix_ms: u64,
    deleted: bool,
    guide_json: Option<&str>,
    progress_json: Option<&str>,
) -> rusqlite::Result<()> {
    tx.execute(
        "INSERT INTO guide_summaries (
             entry_id, guide_kind, title, total_nodes, completed_nodes,
             guide_rev, guide_change_id, progress_rev, progress_change_id,
             reset_epoch, updated_unix_ms, deleted
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)
         ON CONFLICT(entry_id) DO UPDATE SET
             guide_kind = excluded.guide_kind,
             title = excluded.title,
             total_nodes = excluded.total_nodes,
             completed_nodes = excluded.completed_nodes,
             guide_rev = excluded.guide_rev,
             guide_change_id = excluded.guide_change_id,
             progress_rev = excluded.progress_rev,
             progress_change_id = excluded.progress_change_id,
             reset_epoch = excluded.reset_epoch,
             updated_unix_ms = excluded.updated_unix_ms,
             deleted = excluded.deleted",
        params![
            entry_id,
            guide_kind,
            title,
            total_nodes,
            completed_nodes,
            guide_rev,
            guide_change_id,
            progress_rev,
            progress_change_id,
            reset_epoch,
            updated_unix_ms,
            i32::from(deleted),
        ],
    )?;
    tx.execute(
        "INSERT INTO guide_payloads (entry_id, guide_json, progress_json)
         VALUES (?1, ?2, ?3)
         ON CONFLICT(entry_id) DO UPDATE SET
             guide_json = excluded.guide_json,
             progress_json = excluded.progress_json",
        params![entry_id, guide_json, progress_json],
    )?;
    Ok(())
}

fn load_canonical_entry_map(conn: &Connection) -> Result<(HashMap<String, String>, BTreeSet<String>)> {
    let mut game_to_entry: HashMap<i64, String> = HashMap::new();
    {
        let mut q = conn.prepare("SELECT game_id, entry_id FROM entry_revisions")?;
        let rows = q.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))?;
        for row in rows {
            let (game_id, entry_id) = row?;
            game_to_entry.insert(game_id, entry_id);
        }
    }

    let mut links: HashMap<i64, i64> = HashMap::new();
    {
        let mut q = conn.prepare("SELECT source_id, target_id FROM entry_links")?;
        let rows = q.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?)))?;
        for row in rows {
            let (src, tgt) = row?;
            links.insert(src, tgt);
        }
    }

    let mut canonical_of: HashMap<String, String> = HashMap::with_capacity(game_to_entry.len());
    let mut canonical_ids: BTreeSet<String> = BTreeSet::new();

    for (&game_id, entry_id) in &game_to_entry {
        let mut cur = game_id;
        let mut visited = HashSet::new();
        while let Some(&next) = links.get(&cur) {
            if !visited.insert(cur) {
                break;
            }
            cur = next;
        }
        if let Some(target_entry) = game_to_entry.get(&cur) {
            canonical_of.insert(entry_id.clone(), target_entry.clone());
            if !links.contains_key(&game_id) {
                canonical_ids.insert(entry_id.clone());
            }
        }
    }

    Ok((canonical_of, canonical_ids))
}

fn scan_stream(dir: &Path, canonical_of: &HashMap<String, String>) -> Result<StreamScan> {
    let mut candidates: BTreeMap<String, Vec<(Revision, PathBuf)>> = BTreeMap::new();
    let mut max_seen_rev: BTreeMap<String, i64> = BTreeMap::new();

    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        if !entry.file_type()?.is_file() {
            continue;
        }
        let name = entry.file_name();
        let Some((raw_entry_id, rev)) = name.to_str().and_then(Revision::parse) else {
            continue;
        };
        let Some(target_entry_id) = canonical_of.get(raw_entry_id) else {
            continue;
        };
        let max_entry = max_seen_rev.entry(target_entry_id.clone()).or_insert(0);
        if rev.number > *max_entry {
            *max_entry = rev.number;
        }
        candidates
            .entry(target_entry_id.clone())
            .or_default()
            .push((rev, entry.path()));
    }

    for list in candidates.values_mut() {
        list.sort_by(|a, b| b.0.cmp(&a.0));
    }

    Ok(StreamScan {
        candidates,
        max_seen_rev,
    })
}

fn read_bounded(path: &Path, limit: u64) -> Result<Vec<u8>> {
    let file = File::open(path)?;
    let mut buf = Vec::new();
    file.take(limit + 1).read_to_end(&mut buf)?;
    ensure!(buf.len() as u64 <= limit, "file exceeds size limit");
    Ok(buf)
}

fn read_guide_envelope(path: &Path) -> Result<(bool, Option<(Guide, String)>)> {
    let bytes = read_bounded(path, GUIDE_ENVELOPE_LIMIT)?;
    let env: GuideEnvelope = serde_json::from_slice(&bytes)?;
    ensure!(env.schema_version == SCHEMA_VERSION, "unsupported envelope version");
    if env.deleted {
        ensure!(env.guide.is_none(), "deleted guide envelope must omit guide");
        return Ok((true, None));
    }
    let guide_val = env.guide.context("active guide envelope missing guide")?;
    let guide_bytes = serde_json::to_vec(&guide_val)?;
    let (guide, _) =
        parse_and_validate(&guide_bytes).map_err(|r| anyhow::anyhow!("guide invalid: {} error(s)", r.errors.len()))?;
    let canonical_json = serde_json::to_string(&guide)?;
    Ok((false, Some((guide, canonical_json))))
}

fn read_progress_envelope(path: &Path) -> Result<ProgressEnvelope> {
    let bytes = read_bounded(path, PROGRESS_ENVELOPE_LIMIT)?;
    let env: ProgressEnvelope = serde_json::from_slice(&bytes)?;
    ensure!(env.schema_version == SCHEMA_VERSION, "unsupported envelope version");
    ensure!(
        env.progress.schema_version == SCHEMA_VERSION,
        "unsupported progress schema version"
    );
    Ok(env)
}
