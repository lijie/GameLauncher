//! Game guide bridge helpers for `Desktop`.
//!
//! Complex payloads cross the nshm boundary as `serde_json::Value` (matching `cheats.rs`)
//! so TSX gets deterministic discriminated results (`{ ok: true, ... } | { ok: false, error, ... }`)
//! without string parsing or mirroring nested `GuideView` structs as `JsObject`.
//!
//! All operations write metadata-only records via `crate::logs` (`target = "guide"`).
//! Guide bodies, node/event titles, hints, user feedback, raw URLs, and full local file paths
//! are never logged.

use crate::logs;
use game_launcher::{
    self as gl,
    guide::{
        GuideError, GuideImportMode, GuideImportReport, GuideKind, GuideView, MAX_FILE_BYTES,
        ProgressReconciliation, ValidationReport,
    },
};
use serde_json::{Value, json};
use std::fs::File;
use std::io::Read;
use std::path::Path;
use url::Url;
use windows_sys::Win32::UI::Shell::ShellExecuteW;
use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

const MAX_EXTERNAL_URL_BYTES: usize = 4096;

/// Validates that `url` is a safe `http://` or `https://` URL before passing it to the shell.
///
/// Rejects oversized URLs, whitespace or control characters, missing hosts, non-HTTP(S) schemes,
/// and any authority credential segment (including bare `@` before `/`, `\`, `?`, or `#`).
pub(crate) fn validate_http_url(url: &str) -> Result<String, String> {
    if url.is_empty() {
        return Err("empty_url".to_owned());
    }
    if url.len() > MAX_EXTERNAL_URL_BYTES {
        return Err("url_too_long".to_owned());
    }
    if url.chars().any(|ch| ch.is_control() || ch.is_whitespace()) {
        return Err("invalid_chars".to_owned());
    }
    let Some((scheme, rest)) = url.split_once("://") else {
        return Err("missing_scheme_separator".to_owned());
    };
    if !scheme.eq_ignore_ascii_case("http") && !scheme.eq_ignore_ascii_case("https") {
        return Err("unsupported_scheme".to_owned());
    }
    let authority_end = rest.find(['/', '\\', '?', '#']).unwrap_or(rest.len());
    let authority = &rest[..authority_end];
    if authority.is_empty() {
        return Err("empty_host".to_owned());
    }
    if rest
        .split(['/', '?', '#'])
        .next()
        .is_some_and(|segment| segment.contains('\\'))
    {
        return Err("invalid_authority".to_owned());
    }
    if authority.contains('@') {
        return Err("credentials_forbidden".to_owned());
    }

    let parsed = Url::parse(url).map_err(|_| "malformed_url".to_owned())?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return Err("unsupported_scheme".to_owned());
    }
    if !parsed.has_host() || parsed.host_str().is_none_or(str::is_empty) {
        return Err("empty_host".to_owned());
    }
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err("credentials_forbidden".to_owned());
    }
    Ok(parsed.to_string())
}

/// Validates and opens an `http://` or `https://` URL in the default browser.
pub(crate) fn open_http_url(url: &str) -> Result<(), String> {
    let safe_url = match validate_http_url(url) {
        Ok(safe) => safe,
        Err(reason) => {
            logs::warn("guide", &format!("action=open_url status=rejected reason={reason}"));
            return Err("链接格式无效或不受支持".to_owned());
        }
    };
    let verb: Vec<u16> = "open".encode_utf16().chain([0]).collect();
    let wide_url: Vec<u16> = safe_url.encode_utf16().chain([0]).collect();
    // SAFETY: `verb` and `wide_url` are NUL-terminated UTF-16 buffers valid for the call.
    let result = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            verb.as_ptr(),
            wide_url.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            SW_SHOWNORMAL,
        )
    };
    if result as isize <= 32 {
        logs::warn(
            "guide",
            &format!("action=open_url status=failed code={}", result as isize),
        );
        return Err("无法在默认浏览器中打开链接".to_owned());
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Metadata-only log formatters
// ---------------------------------------------------------------------------

fn kind_label(kind: GuideKind) -> &'static str {
    match kind {
        GuideKind::Walkthrough => "walkthrough",
        GuideKind::Reference => "reference",
    }
}

pub(crate) fn format_guide_error_log(
    action: &str,
    game_id: i64,
    detail: &str,
    error_code: &str,
) -> String {
    format!("action={action} game_id={game_id} detail={detail} status=error error={error_code}")
}

pub(crate) fn format_prompt_ok_log(game_id: i64, template_id: &str) -> String {
    format!("action=prompt game_id={game_id} template={template_id} status=ok")
}

pub(crate) fn format_import_ok_log(
    game_id: i64,
    mode: &str,
    report: &GuideImportReport,
) -> String {
    format!(
        "action=import game_id={game_id} mode={mode} status=ok guide_kind={} nodes={} events={} missables={} sections={} matched_nodes={} added_nodes={} removed_completed_nodes={} removed_completed_events={} kind_changed={} progress_reset={}",
        kind_label(report.summary.guide_kind),
        report.summary.nodes,
        report.summary.events,
        report.summary.missables,
        report.summary.sections,
        report.reconciliation.matched_nodes,
        report.reconciliation.added_nodes,
        report.reconciliation.removed_completed_nodes,
        report.reconciliation.removed_completed_events,
        report.reconciliation.kind_changed,
        report.progress_reset,
    )
}

pub(crate) fn format_progress_loss_log(
    game_id: i64,
    mode: &str,
    rec: &ProgressReconciliation,
) -> String {
    format!(
        "action=import game_id={game_id} mode={mode} status=blocked error=progress_loss_blocked removed_completed_nodes={} removed_completed_events={} kind_changed={}",
        rec.removed_completed_nodes, rec.removed_completed_events, rec.kind_changed,
    )
}

pub(crate) fn format_validation_error_log(
    game_id: i64,
    mode: &str,
    report: &ValidationReport,
) -> String {
    let mut codes: Vec<&str> = report.errors.iter().map(|err| err.code).collect();
    codes.sort_unstable();
    codes.dedup();
    format!(
        "action=import game_id={game_id} mode={mode} status=rejected error=validation_failed error_count={} codes={}",
        report.errors.len(),
        codes.join(","),
    )
}

pub(crate) fn format_change_ok_log(
    game_id: i64,
    op: &str,
    view: Option<&GuideView>,
) -> String {
    match view {
        Some(view) => format!(
            "action=change op={op} game_id={game_id} status=ok guide_kind={} completed_nodes={} total_nodes={}",
            kind_label(view.guide_kind),
            view.completed_nodes,
            view.total_nodes,
        ),
        None => format!("action=change op={op} game_id={game_id} status=ok deleted=true"),
    }
}

pub(crate) fn format_guide_sync_log(guides: &gl::GuideSync) -> String {
    format!(
        "published_guides={} received_guides={} published_progress={} received_progress={} skipped_corrupt={} warnings={}",
        guides.published_guides,
        guides.received_guides,
        guides.published_progress,
        guides.received_progress,
        guides.skipped_corrupt,
        guides.warnings.len(),
    )
}

// ---------------------------------------------------------------------------
// Library bridge helpers
// ---------------------------------------------------------------------------

fn lookup_game_title(library: &gl::Library, game_id: i64) -> Result<String, String> {
    for archived in [false, true] {
        let games = library
            .browse(archived, false)
            .map_err(|error| format!("{error:#}"))?;
        if let Some(game) = games.into_iter().find(|game| game.id == game_id) {
            return Ok(game.title);
        }
    }
    if library.entry_details(game_id).is_ok() {
        return Err(format!("游戏条目 {game_id} 已合并到其他条目，请使用目标条目 ID"));
    }
    Err(format!("找不到游戏条目 {game_id}"))
}

fn parse_import_mode(mode: &str) -> Option<GuideImportMode> {
    match mode {
        "safe" => Some(GuideImportMode::Safe),
        "allow_progress_loss" => Some(GuideImportMode::AllowProgressLoss),
        "reset_progress" => Some(GuideImportMode::ResetProgress),
        _ => None,
    }
}

fn change_op_name(change: &gl::GuideChange) -> &'static str {
    match change {
        gl::GuideChange::SetEvent { .. } => "set_event",
        gl::GuideChange::CompleteNode { .. } => "complete_node",
        gl::GuideChange::SetZeroEventNodeStatus { .. } => "set_zero_event_node_status",
        gl::GuideChange::ResetProgress => "reset_progress",
        gl::GuideChange::Delete => "delete",
    }
}

fn read_guide_file_bounded(path: &Path) -> Result<Vec<u8>, std::io::ErrorKind> {
    let file = File::open(path).map_err(|err| err.kind())?;
    let mut bytes = Vec::new();
    file.take((MAX_FILE_BYTES + 1) as u64)
        .read_to_end(&mut bytes)
        .map_err(|err| err.kind())?;
    Ok(bytes)
}

pub(crate) fn guide_prompt_with_library(
    library: &gl::Library,
    cli_path: &Path,
    game_id: i64,
    template_id: &str,
    user_feedback: Option<&str>,
) -> Result<String, String> {
    let Some(template) = gl::prompts::find_guide(template_id) else {
        logs::warn(
            "guide",
            &format_guide_error_log("prompt", game_id, "unknown", "unknown_template"),
        );
        return Err(format!("未知的攻略提示词模板：{template_id}"));
    };
    let title = match lookup_game_title(library, game_id) {
        Ok(title) => title,
        Err(message) => {
            logs::warn(
                "guide",
                &format_guide_error_log("prompt", game_id, template_id, "game_unavailable"),
            );
            return Err(message);
        }
    };
    let cli_command = if cli_path.is_file() {
        cli_path.display().to_string()
    } else {
        String::new()
    };
    logs::info("guide", &format_prompt_ok_log(game_id, template_id));
    Ok(gl::prompts::fill_guide(
        template,
        &title,
        game_id,
        &cli_command,
        user_feedback,
    ))
}

pub(crate) fn guide_view_with_library(
    library: &gl::Library,
    game_id: i64,
) -> Result<Value, String> {
    match library.read_guide_view(game_id) {
        Ok(None) => Ok(Value::Null),
        Ok(Some(view)) => serde_json::to_value(&view).map_err(|error| {
            logs::error(
                "guide",
                &format_guide_error_log("view", game_id, "read", "serialize_failed"),
            );
            format!("无法序列化攻略视图：{error}")
        }),
        Err(error) => {
            logs::error(
                "guide",
                &format_guide_error_log("view", game_id, "read", "read_failed"),
            );
            Err(format!("{error:#}"))
        }
    }
}

pub(crate) fn guide_import_with_library(
    library: &mut gl::Library,
    game_id: i64,
    path: &Path,
    mode: &str,
) -> Result<Value, String> {
    let Some(import_mode) = parse_import_mode(mode) else {
        logs::warn(
            "guide",
            &format_guide_error_log("import", game_id, "invalid", "invalid_mode"),
        );
        return Ok(json!({
            "ok": false,
            "error": "invalid_mode",
            "message": format!("不支持的导入模式：{mode}"),
        }));
    };
    let bytes = match read_guide_file_bounded(path) {
        Ok(bytes) => bytes,
        Err(kind) => {
            logs::error(
                "guide",
                &format_guide_error_log("import", game_id, mode, "io_error"),
            );
            return Ok(json!({
                "ok": false,
                "error": "io_error",
                "message": format!("无法读取攻略文件（{kind:?}）"),
            }));
        }
    };
    match library.import_guide(game_id, &bytes, import_mode, false) {
        Ok(report) => {
            logs::info("guide", &format_import_ok_log(game_id, mode, &report));
            serde_json::to_value(&report).map_err(|error| {
                logs::error(
                    "guide",
                    &format_guide_error_log("import", game_id, mode, "serialize_failed"),
                );
                format!("无法序列化导入报告：{error}")
            })
        }
        Err(GuideError::ProgressLossBlocked(rec)) => {
            logs::warn("guide", &format_progress_loss_log(game_id, mode, &rec));
            Ok(json!({
                "ok": false,
                "error": "progress_loss_blocked",
                "removed_completed_nodes": rec.removed_completed_nodes,
                "removed_completed_events": rec.removed_completed_events,
                "removed_completed_node_ids": rec.removed_completed_node_ids,
                "removed_completed_event_ids": rec.removed_completed_event_ids,
                "kind_changed": rec.kind_changed,
            }))
        }
        Err(GuideError::Validation(report)) => {
            logs::warn("guide", &format_validation_error_log(game_id, mode, &report));
            Ok(json!({
                "ok": false,
                "error": "validation_failed",
                "errors": report.errors,
                "summary": report.summary,
            }))
        }
        Err(GuideError::StaleGuide(message)) => {
            logs::warn(
                "guide",
                &format_guide_error_log("import", game_id, mode, "stale_guide"),
            );
            Ok(json!({
                "ok": false,
                "error": "stale_guide",
                "message": message,
            }))
        }
        Err(GuideError::InvalidOperation(message)) => {
            logs::error(
                "guide",
                &format_guide_error_log("import", game_id, mode, "invalid_operation"),
            );
            Ok(json!({
                "ok": false,
                "error": "invalid_operation",
                "message": message,
            }))
        }
    }
}

pub(crate) fn guide_change_with_library(
    library: &mut gl::Library,
    game_id: i64,
    payload: Value,
) -> Result<Value, String> {
    let change: gl::GuideChange = match serde_json::from_value(payload) {
        Ok(change) => change,
        Err(_) => {
            logs::warn(
                "guide",
                &format_guide_error_log("change", game_id, "unknown", "invalid_payload"),
            );
            return Ok(json!({
                "ok": false,
                "error": "invalid_payload",
                "message": "无效的攻略操作参数",
            }));
        }
    };
    let op = change_op_name(&change);
    match library.guide_change(game_id, change) {
        Ok(view) => {
            logs::info("guide", &format_change_ok_log(game_id, op, view.as_ref()));
            Ok(json!({
                "ok": true,
                "view": view,
            }))
        }
        Err(GuideError::StaleGuide(message)) => {
            logs::warn(
                "guide",
                &format_guide_error_log("change", game_id, op, "stale_guide"),
            );
            Ok(json!({
                "ok": false,
                "error": "stale_guide",
                "message": message,
            }))
        }
        Err(GuideError::InvalidOperation(message)) => {
            logs::error(
                "guide",
                &format_guide_error_log("change", game_id, op, "invalid_operation"),
            );
            Ok(json!({
                "ok": false,
                "error": "invalid_operation",
                "message": message,
            }))
        }
        Err(GuideError::Validation(_)) => {
            logs::error(
                "guide",
                &format_guide_error_log("change", game_id, op, "validation_failed"),
            );
            Ok(json!({
                "ok": false,
                "error": "validation_failed",
                "message": "攻略校验失败",
            }))
        }
        Err(GuideError::ProgressLossBlocked(_)) => {
            logs::error(
                "guide",
                &format_guide_error_log("change", game_id, op, "progress_loss_blocked"),
            );
            Ok(json!({
                "ok": false,
                "error": "progress_loss_blocked",
                "message": "操作会丢失已有进度",
            }))
        }
    }
}

// ---------------------------------------------------------------------------
// Directory entry points for `Desktop`
// ---------------------------------------------------------------------------

fn open_library(dir: &Path, action: &str, game_id: i64) -> Result<gl::Library, String> {
    gl::Library::open(dir).map_err(|error| {
        logs::error(
            "guide",
            &format_guide_error_log(action, game_id, "library", "open_library_failed"),
        );
        format!("{error:#}")
    })
}

pub fn guide_prompt(
    dir: &Path,
    cli_path: &Path,
    game_id: i64,
    template_id: &str,
    user_feedback: Option<&str>,
) -> Result<String, String> {
    let library = open_library(dir, "prompt", game_id)?;
    guide_prompt_with_library(&library, cli_path, game_id, template_id, user_feedback)
}

pub fn guide_view(dir: &Path, game_id: i64) -> Result<Value, String> {
    let library = open_library(dir, "view", game_id)?;
    guide_view_with_library(&library, game_id)
}

pub fn guide_import(dir: &Path, game_id: i64, path: &Path, mode: &str) -> Result<Value, String> {
    let mut library = open_library(dir, "import", game_id)?;
    guide_import_with_library(&mut library, game_id, path, mode)
}

pub fn guide_change(dir: &Path, game_id: i64, payload: Value) -> Result<Value, String> {
    let mut library = open_library(dir, "change", game_id)?;
    guide_change_with_library(&mut library, game_id, payload)
}

#[cfg(test)]
mod tests {
    use super::*;
    use game_launcher::{
        Installation,
        guide::{ValidationError, ValidationSummary},
    };

    fn sample_walkthrough_json(body_sentinel: &str) -> String {
        json!({
            "schema_version": 1,
            "guide_kind": "walkthrough",
            "meta": {
                "title": body_sentinel,
                "summary": body_sentinel,
            },
            "references": [
                { "title": "Ref", "url": "https://example.com/ref" }
            ],
            "walkthrough": {
                "nodes": [
                    {
                        "id": "node_one",
                        "title": body_sentinel,
                        "summary": body_sentinel,
                        "events": [
                            {
                                "id": "evt_one",
                                "title": body_sentinel,
                                "missable": true,
                                "action_hint": body_sentinel,
                                "spoiler_reason": body_sentinel,
                            }
                        ]
                    }
                ],
                "edges": []
            }
        })
        .to_string()
    }

    fn setup_library() -> (tempfile::TempDir, gl::Library, i64) {
        let dir = tempfile::tempdir().unwrap();
        let exe = dir.path().join("Game.exe");
        std::fs::write(&exe, "bin").unwrap();
        let mut library = gl::Library::open(dir.path()).unwrap();
        let game = library
            .add(
                "Tactics Ogre".into(),
                Installation {
                    executable: exe,
                    args: vec![],
                    working_directory: None,
                    save_directory: None,
                },
                None,
            )
            .unwrap();
        (dir, library, game.id)
    }

    #[test]
    fn validate_http_url_accepts_valid_http_and_https_urls() {
        assert!(validate_http_url("https://example.com/guide?a=1&b=2#sec").is_ok());
        assert!(validate_http_url("http://example.org/walkthrough").is_ok());
        assert!(validate_http_url("https://www.youtube.com/@SomeChannel").is_ok());
        assert!(validate_http_url("HTTPS://EXAMPLE.COM/path").is_ok());
    }

    #[test]
    fn validate_http_url_rejects_unsafe_or_malformed_urls() {
        let oversized = format!("https://example.com/{}", "a".repeat(MAX_EXTERNAL_URL_BYTES));
        for url in [
            "",
            "not-a-url",
            "https:///missing-host",
            "https://",
            "file:///C:/Windows/System32/cmd.exe",
            "javascript:alert(1)",
            "data:text/html,<script>alert(1)</script>",
            "https://user:pass@example.com/guide",
            "https://user@example.com/guide",
            "https://@example.com/guide",
            "https://example.com\\@evil.com",
            "https://user:pass\\@example.com",
            "https://example.com/path with spaces",
            "https://example.com/\r\nInjected",
            "https://example.com/\tfoo",
            " https://example.com/",
            "https:example.com/missing-slashes",
            oversized.as_str(),
        ] {
            assert!(
                validate_http_url(url).is_err(),
                "expected URL to be rejected: {url:?}"
            );
        }
    }

    #[test]
    fn open_http_url_rejects_invalid_url_without_spawning() {
        assert!(open_http_url("javascript:alert(1)").is_err());
        assert!(open_http_url("file:///C:/secret.txt").is_err());
        assert!(open_http_url("https://user:pass@example.com").is_err());
    }

    #[test]
    fn guide_log_formatters_include_metadata_and_exclude_body_and_paths() {
        let sentinel_body = "SECRET_GUIDE_BODY_TEXT_987654";
        let sentinel_path = r"C:\Users\SecretPlayer\Guides\tactics.json";

        let report = GuideImportReport {
            ok: true,
            dry_run: false,
            mode: GuideImportMode::Safe,
            summary: ValidationSummary {
                guide_kind: GuideKind::Walkthrough,
                nodes: 12,
                events: 34,
                missables: 5,
                sections: 2,
            },
            reconciliation: ProgressReconciliation {
                matched_nodes: 10,
                added_nodes: 2,
                removed_completed_nodes: 0,
                removed_completed_events: 0,
                removed_completed_node_ids: vec![],
                removed_completed_event_ids: vec![],
                kind_changed: false,
            },
            progress_reset: false,
        };
        let import_line = format_import_ok_log(42, "safe", &report);
        assert!(import_line.contains("game_id=42"));
        assert!(import_line.contains("mode=safe"));
        assert!(import_line.contains("guide_kind=walkthrough"));
        assert!(import_line.contains("nodes=12"));
        assert!(import_line.contains("events=34"));
        assert!(!import_line.contains(sentinel_body));
        assert!(!import_line.contains(sentinel_path));

        let blocked_line = format_progress_loss_log(
            42,
            "safe",
            &ProgressReconciliation {
                matched_nodes: 1,
                added_nodes: 0,
                removed_completed_nodes: 2,
                removed_completed_events: 3,
                removed_completed_node_ids: vec![sentinel_body.into()],
                removed_completed_event_ids: vec![sentinel_path.into()],
                kind_changed: true,
            },
        );
        assert!(blocked_line.contains("progress_loss_blocked"));
        assert!(blocked_line.contains("removed_completed_nodes=2"));
        assert!(blocked_line.contains("removed_completed_events=3"));
        assert!(!blocked_line.contains(sentinel_body));
        assert!(!blocked_line.contains(sentinel_path));

        let validation_line = format_validation_error_log(
            42,
            "safe",
            &ValidationReport {
                ok: false,
                errors: vec![ValidationError {
                    path: "walkthrough.nodes[0].title".into(),
                    code: gl::guide::ERR_EMPTY_REQUIRED_FIELD,
                    message: format!("{sentinel_body} {sentinel_path}"),
                }],
                summary: None,
            },
        );
        assert!(validation_line.contains("error=validation_failed"));
        assert!(validation_line.contains("codes=empty_required_field"));
        assert!(!validation_line.contains(sentinel_body));
        assert!(!validation_line.contains(sentinel_path));

        let sync_line = format_guide_sync_log(&gl::GuideSync {
            published_guides: 1,
            received_guides: 2,
            published_progress: 3,
            received_progress: 4,
            skipped_corrupt: 5,
            warnings: vec!["w1".into()],
        });
        assert!(sync_line.contains("published_guides=1"));
        assert!(sync_line.contains("received_guides=2"));
        assert!(sync_line.contains("published_progress=3"));
        assert!(sync_line.contains("received_progress=4"));
        assert!(sync_line.contains("skipped_corrupt=5"));
        assert!(sync_line.contains("warnings=1"));
    }

    #[test]
    fn guide_bridge_round_trips_prompt_import_view_change_and_delete() {
        let (dir, mut library, game_id) = setup_library();
        let sentinel = "UNIQUE_GUIDE_SENTINEL_TEXT";
        let guide_path = dir.path().join("guide.json");
        std::fs::write(&guide_path, sample_walkthrough_json(sentinel)).unwrap();

        // Missing CLI falls back to `game-launcher`.
        let prompt = guide_prompt_with_library(
            &library,
            &dir.path().join("missing-cli.exe"),
            game_id,
            "create-game-guide",
            None,
        )
        .unwrap();
        assert!(prompt.contains("Tactics Ogre"));
        assert!(prompt.contains("game-launcher guide validate"));

        // Initially null view.
        assert_eq!(guide_view_with_library(&library, game_id).unwrap(), Value::Null);

        // Import guide.
        let imported =
            guide_import_with_library(&mut library, game_id, &guide_path, "safe").unwrap();
        assert_eq!(imported["ok"], true);
        assert_eq!(imported["summary"]["nodes"], 1);

        // View reflects imported guide.
        let view = guide_view_with_library(&library, game_id).unwrap();
        assert_eq!(view["guide_kind"], "walkthrough");
        assert_eq!(view["total_nodes"], 1);
        assert_eq!(view["completed_nodes"], 0);

        // Complete event via guide_change.
        let changed = guide_change_with_library(
            &mut library,
            game_id,
            json!({
                "action": "set_event",
                "event_id": "evt_one",
                "status": "completed"
            }),
        )
        .unwrap();
        assert_eq!(changed["ok"], true);
        assert_eq!(changed["view"]["completed_nodes"], 1);

        // Progress loss blocked on removing completed event in safe mode.
        let smaller_path = dir.path().join("smaller.json");
        std::fs::write(
            &smaller_path,
            json!({
                "schema_version": 1,
                "guide_kind": "walkthrough",
                "meta": { "title": "v2" },
                "references": [{ "title": "Ref", "url": "https://example.com/ref" }],
                "walkthrough": {
                    "nodes": [{ "id": "node_two", "title": "n2", "events": [] }],
                    "edges": []
                }
            })
            .to_string(),
        )
        .unwrap();
        let blocked =
            guide_import_with_library(&mut library, game_id, &smaller_path, "safe").unwrap();
        assert_eq!(blocked["ok"], false);
        assert_eq!(blocked["error"], "progress_loss_blocked");
        assert_eq!(blocked["removed_completed_events"], 1);

        // Invalid event ID returns stale_guide.
        let stale = guide_change_with_library(
            &mut library,
            game_id,
            json!({
                "action": "set_event",
                "event_id": "evt_missing",
                "status": "completed"
            }),
        )
        .unwrap();
        assert_eq!(stale["ok"], false);
        assert_eq!(stale["error"], "stale_guide");

        // Format check ensures sentinel never appears in log formatter output.
        let view_struct = library.read_guide_view(game_id).unwrap().unwrap();
        let change_log = format_change_ok_log(game_id, "set_event", Some(&view_struct));
        assert!(change_log.contains("completed_nodes=1"));
        assert!(!change_log.contains(sentinel));

        // Delete clears view.
        let deleted = guide_change_with_library(
            &mut library,
            game_id,
            json!({ "action": "delete" }),
        )
        .unwrap();
        assert_eq!(deleted["ok"], true);
        assert_eq!(deleted["view"], Value::Null);
        assert_eq!(guide_view_with_library(&library, game_id).unwrap(), Value::Null);
    }

    #[test]
    fn guide_prompt_rejects_missing_and_merged_source_games() {
        let (dir, mut library, source_id) = setup_library();
        assert!(
            guide_prompt_with_library(
                &library,
                &dir.path().join("missing.exe"),
                999_999,
                "create-game-guide",
                None,
            )
            .is_err()
        );

        let exe2 = dir.path().join("Game2.exe");
        std::fs::write(&exe2, "bin2").unwrap();
        let target = library
            .add(
                "Target".into(),
                Installation {
                    executable: exe2,
                    args: vec![],
                    working_directory: None,
                    save_directory: None,
                },
                None,
            )
            .unwrap();
        drop(library);
        gl::associate_game(
            dir.path(),
            source_id,
            target.id,
            Some(gl::InstallationChoice::Target),
        )
        .unwrap();
        let library = gl::Library::open(dir.path()).unwrap();

        let err = guide_prompt_with_library(
            &library,
            &dir.path().join("missing.exe"),
            source_id,
            "create-game-guide",
            None,
        )
        .unwrap_err();
        assert!(err.contains("已合并"));
    }
}
