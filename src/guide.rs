//! Core game guide Schema v1, deterministic validator, state machine, view projection,
//! and progress reconciliation.
//!
//! Zero extra dependencies beyond `std`, `serde`, and `serde_json`.

use serde::{Deserialize, Serialize};
use std::cmp::Reverse;
use std::collections::{BTreeMap, BinaryHeap, HashMap, HashSet};
use std::fmt;
use std::net::{Ipv4Addr, Ipv6Addr};

pub const SCHEMA_VERSION: u32 = 1;
pub const MAX_FILE_BYTES: usize = 2_097_152;
pub const MAX_NODES: usize = 500;
pub const MAX_EVENTS: usize = 5_000;
pub const MAX_EDGES: usize = 2_000;
pub const MAX_IMAGES: usize = 500;
pub const MAX_VIDEOS: usize = 500;

pub const ERR_FILE_TOO_LARGE: &str = "file_too_large";
pub const ERR_INVALID_JSON: &str = "invalid_json";
pub const ERR_UNSUPPORTED_SCHEMA_VERSION: &str = "unsupported_schema_version";
pub const ERR_INVALID_ID: &str = "invalid_id";
pub const ERR_DUPLICATE_ID: &str = "duplicate_id";
pub const ERR_EMPTY_REQUIRED_FIELD: &str = "empty_required_field";
pub const ERR_DANGLING_REFERENCE: &str = "dangling_reference";
pub const ERR_SELF_LOOP: &str = "self_loop";
pub const ERR_DUPLICATE_EDGE: &str = "duplicate_edge";
pub const ERR_CYCLE_DETECTED: &str = "cycle_detected";
pub const ERR_INVALID_DEADLINE: &str = "invalid_deadline";
pub const ERR_INVALID_URL: &str = "invalid_url";
pub const ERR_LIMIT_EXCEEDED: &str = "limit_exceeded";
pub const ERR_INVALID_FIELD: &str = "invalid_field";

// ---------------------------------------------------------------------------
// Schema v1 types
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GuideKind {
    Walkthrough,
    Reference,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Guide {
    pub schema_version: u32,
    pub guide_kind: GuideKind,
    pub meta: GuideMeta,
    pub references: Vec<ReferenceLink>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub walkthrough: Option<Walkthrough>,
    #[serde(default)]
    pub reference_sections: Vec<ReferenceSection>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GuideMeta {
    pub title: String,
    #[serde(default)]
    pub game_version: String,
    #[serde(default)]
    pub language: String,
    #[serde(default)]
    pub spoiler_policy: String,
    #[serde(default)]
    pub summary: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReferenceLink {
    pub title: String,
    pub url: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Walkthrough {
    pub nodes: Vec<GuideNode>,
    #[serde(default)]
    pub edges: Vec<GuideEdge>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GuideNode {
    pub id: String,
    #[serde(default)]
    pub chapter: String,
    #[serde(default)]
    pub branch: String,
    pub title: String,
    #[serde(default)]
    pub summary: String,
    #[serde(default)]
    pub events: Vec<GuideEvent>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GuideEdge {
    pub from: String,
    pub to: String,
    #[serde(default)]
    pub label: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GuideEvent {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub missable: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub deadline_node_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub action_hint: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spoiler_reason: Option<String>,
    #[serde(default)]
    pub images: Vec<MediaImage>,
    #[serde(default)]
    pub videos: Vec<MediaVideo>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MediaImage {
    pub url: String,
    pub caption: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_page_url: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MediaVideo {
    pub title: String,
    pub url: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timestamp: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReferenceSection {
    pub id: String,
    pub title: String,
    pub items: Vec<ReferenceItem>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReferenceItem {
    pub title: String,
    pub body: String,
    #[serde(default)]
    pub images: Vec<MediaImage>,
    #[serde(default)]
    pub videos: Vec<MediaVideo>,
}

// ---------------------------------------------------------------------------
// Progress, import, reconciliation, view & error types
// ---------------------------------------------------------------------------

fn default_schema_version() -> u32 {
    SCHEMA_VERSION
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NodeStatus {
    #[default]
    NotStarted,
    InProgress,
    Completed,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EventStatus {
    #[default]
    Pending,
    Completed,
    Missed,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GuideImportMode {
    #[default]
    Safe,
    AllowProgressLoss,
    ResetProgress,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GuideProgress {
    #[serde(default = "default_schema_version")]
    pub schema_version: u32,
    #[serde(default)]
    pub nodes: BTreeMap<String, NodeStatus>,
    #[serde(default)]
    pub events: BTreeMap<String, EventStatus>,
}

impl Default for GuideProgress {
    fn default() -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            nodes: BTreeMap::new(),
            events: BTreeMap::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ValidationError {
    pub path: String,
    pub code: &'static str,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ValidationSummary {
    pub guide_kind: GuideKind,
    pub nodes: usize,
    pub events: usize,
    pub missables: usize,
    pub sections: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ValidationReport {
    pub ok: bool,
    pub errors: Vec<ValidationError>,
    pub summary: Option<ValidationSummary>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProgressReconciliation {
    pub matched_nodes: usize,
    pub added_nodes: usize,
    pub removed_completed_nodes: usize,
    pub removed_completed_events: usize,
    pub removed_completed_node_ids: Vec<String>,
    pub removed_completed_event_ids: Vec<String>,
    pub kind_changed: bool,
}

impl ProgressReconciliation {
    pub fn has_progress_loss(&self) -> bool {
        self.removed_completed_nodes > 0 || self.removed_completed_events > 0 || self.kind_changed
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct GuideImportReport {
    pub ok: bool,
    pub dry_run: bool,
    pub mode: GuideImportMode,
    pub summary: ValidationSummary,
    pub reconciliation: ProgressReconciliation,
    pub progress_reset: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct GuideView {
    pub schema_version: u32,
    pub guide_kind: GuideKind,
    pub meta: GuideMeta,
    pub references: Vec<ReferenceLink>,
    pub total_nodes: u32,
    pub completed_nodes: u32,
    pub completion_percent: u32,
    pub nodes: Vec<GuideNodeView>,
    pub reference_sections: Vec<ReferenceSection>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct GuideNodeView {
    pub id: String,
    pub chapter: String,
    pub branch: String,
    pub title: String,
    pub summary: String,
    pub status: NodeStatus,
    pub has_events: bool,
    pub missed_count: u32,
    pub missable_pending_count: u32,
    pub predecessors: Vec<String>,
    pub successors: Vec<String>,
    pub events: Vec<GuideEventView>,
    pub deadline_reminders: Vec<DeadlineReminderView>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct GuideEventView {
    pub id: String,
    pub title: String,
    pub status: EventStatus,
    pub missable: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub deadline_node_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub action_hint: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub spoiler_reason: Option<String>,
    pub images: Vec<MediaImage>,
    pub videos: Vec<MediaVideo>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DeadlineReminderView {
    pub event_id: String,
    pub event_title: String,
    pub owner_node_id: String,
    pub owner_node_title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub action_hint: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub spoiler_reason: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GuideError {
    Validation(ValidationReport),
    ProgressLossBlocked(ProgressReconciliation),
    StaleGuide(String),
    InvalidOperation(String),
}

impl fmt::Display for GuideError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Validation(report) => {
                write!(f, "guide validation failed ({} error(s))", report.errors.len())?;
                if let Some(first) = report.errors.first() {
                    write!(f, ": [{}] {} - {}", first.code, first.path, first.message)?;
                }
                Ok(())
            }
            Self::ProgressLossBlocked(rec) => write!(
                f,
                "import blocked to protect existing progress (removed_completed_nodes={}, removed_completed_events={}, kind_changed={})",
                rec.removed_completed_nodes, rec.removed_completed_events, rec.kind_changed
            ),
            Self::StaleGuide(msg) => write!(f, "stale guide reference: {msg}"),
            Self::InvalidOperation(msg) => write!(f, "invalid guide operation: {msg}"),
        }
    }
}

impl std::error::Error for GuideError {}

// ---------------------------------------------------------------------------
// Validation
// ---------------------------------------------------------------------------

pub fn validate_json(bytes: &[u8]) -> ValidationReport {
    match parse_and_validate(bytes) {
        Ok((_, report)) | Err(report) => report,
    }
}

pub fn parse_and_validate(bytes: &[u8]) -> Result<(Guide, ValidationReport), ValidationReport> {
    if bytes.len() > MAX_FILE_BYTES {
        return Err(single_error_report(
            "$",
            ERR_FILE_TOO_LARGE,
            format!(
                "file size {} bytes exceeds maximum {} bytes",
                bytes.len(),
                MAX_FILE_BYTES
            ),
        ));
    }

    let text = match std::str::from_utf8(bytes) {
        Ok(s) => s,
        Err(err) => {
            return Err(single_error_report(
                "$",
                ERR_INVALID_JSON,
                format!("file is not valid UTF-8: {err}"),
            ));
        }
    };

    let guide: Guide = match serde_json::from_str(text) {
        Ok(g) => g,
        Err(err) => {
            return Err(single_error_report(
                "$",
                ERR_INVALID_JSON,
                err.to_string(),
            ));
        }
    };

    let report = validate_guide(&guide);
    if report.ok {
        Ok((guide, report))
    } else {
        Err(report)
    }
}

fn single_error_report(path: &str, code: &'static str, message: String) -> ValidationReport {
    ValidationReport {
        ok: false,
        errors: vec![ValidationError {
            path: path.to_owned(),
            code,
            message,
        }],
        summary: None,
    }
}

fn push_err(errors: &mut Vec<ValidationError>, path: impl Into<String>, code: &'static str, message: impl Into<String>) {
    errors.push(ValidationError {
        path: path.into(),
        code,
        message: message.into(),
    });
}

fn is_blank(s: &str) -> bool {
    s.trim().is_empty()
}

fn is_valid_id(id: &str) -> bool {
    let bytes = id.as_bytes();
    if !(2..=64).contains(&bytes.len()) {
        return false;
    }
    let first = bytes[0];
    if !(first.is_ascii_lowercase() || first.is_ascii_digit()) {
        return false;
    }
    bytes[1..]
        .iter()
        .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || *b == b'_' || *b == b'-')
}

fn validate_id(
    errors: &mut Vec<ValidationError>,
    path: &str,
    id: &str,
    label: &str,
) -> bool {
    if is_blank(id) {
        push_err(errors, path, ERR_EMPTY_REQUIRED_FIELD, format!("{label} must not be blank"));
        return false;
    }
    if !is_valid_id(id) {
        push_err(
            errors,
            path,
            ERR_INVALID_ID,
            format!("{label} '{id}' must be 2..=64 ASCII chars, start with [a-z0-9], and contain only [a-z0-9_-]"),
        );
        return false;
    }
    true
}

fn validate_guide(guide: &Guide) -> ValidationReport {
    let mut errors = Vec::new();
    let mut total_events = 0usize;
    let mut total_missables = 0usize;
    let mut total_images = 0usize;
    let mut total_videos = 0usize;
    let mut total_nodes = 0usize;

    if guide.schema_version != SCHEMA_VERSION {
        push_err(
            &mut errors,
            "schema_version",
            ERR_UNSUPPORTED_SCHEMA_VERSION,
            format!(
                "unsupported schema_version {}; expected {}",
                guide.schema_version, SCHEMA_VERSION
            ),
        );
    }

    if is_blank(&guide.meta.title) {
        push_err(
            &mut errors,
            "meta.title",
            ERR_EMPTY_REQUIRED_FIELD,
            "meta.title must not be blank",
        );
    }

    if guide.references.is_empty() {
        push_err(
            &mut errors,
            "references",
            ERR_EMPTY_REQUIRED_FIELD,
            "references must contain at least one link",
        );
    } else {
        for (i, link) in guide.references.iter().enumerate() {
            let base = format!("references[{i}]");
            if is_blank(&link.title) {
                push_err(
                    &mut errors,
                    format!("{base}.title"),
                    ERR_EMPTY_REQUIRED_FIELD,
                    "reference title must not be blank",
                );
            }
            if is_blank(&link.url) {
                push_err(
                    &mut errors,
                    format!("{base}.url"),
                    ERR_EMPTY_REQUIRED_FIELD,
                    "reference url must not be blank",
                );
            } else if let Err(reason) = validate_http_url(&link.url, false) {
                push_err(&mut errors, format!("{base}.url"), ERR_INVALID_URL, reason);
            }
        }
    }

    match guide.guide_kind {
        GuideKind::Walkthrough => match &guide.walkthrough {
            None => {
                push_err(
                    &mut errors,
                    "walkthrough",
                    ERR_EMPTY_REQUIRED_FIELD,
                    "walkthrough is required when guide_kind is 'walkthrough'",
                );
            }
            Some(wt) => {
                total_nodes = wt.nodes.len();
                let total_edges = wt.edges.len();
                if wt.nodes.is_empty() {
                    push_err(
                        &mut errors,
                        "walkthrough.nodes",
                        ERR_EMPTY_REQUIRED_FIELD,
                        "walkthrough.nodes must not be empty",
                    );
                }
                if total_nodes > MAX_NODES {
                    push_err(
                        &mut errors,
                        "walkthrough.nodes",
                        ERR_LIMIT_EXCEEDED,
                        format!("nodes count {total_nodes} exceeds limit {MAX_NODES}"),
                    );
                }
                if total_edges > MAX_EDGES {
                    push_err(
                        &mut errors,
                        "walkthrough.edges",
                        ERR_LIMIT_EXCEEDED,
                        format!("edges count {total_edges} exceeds limit {MAX_EDGES}"),
                    );
                }

                validate_walkthrough(
                    wt,
                    &mut errors,
                    &mut total_events,
                    &mut total_missables,
                    &mut total_images,
                    &mut total_videos,
                );
            }
        },
        GuideKind::Reference => {
            if let Some(wt) = &guide.walkthrough {
                total_nodes = wt.nodes.len();
                for node in &wt.nodes {
                    total_events += node.events.len();
                    for event in &node.events {
                        if event.missable {
                            total_missables += 1;
                        }
                        total_images += event.images.len();
                        total_videos += event.videos.len();
                    }
                }
                push_err(
                    &mut errors,
                    "walkthrough",
                    ERR_INVALID_FIELD,
                    "walkthrough must be omitted or null when guide_kind is 'reference'",
                );
            }
            if guide.reference_sections.is_empty() {
                push_err(
                    &mut errors,
                    "reference_sections",
                    ERR_EMPTY_REQUIRED_FIELD,
                    "reference_sections must not be empty when guide_kind is 'reference'",
                );
            }
        }
    }

    validate_reference_sections(
        &guide.reference_sections,
        &mut errors,
        &mut total_images,
        &mut total_videos,
    );

    if total_events > MAX_EVENTS {
        push_err(
            &mut errors,
            "walkthrough.nodes",
            ERR_LIMIT_EXCEEDED,
            format!("events count {total_events} exceeds limit {MAX_EVENTS}"),
        );
    }
    if total_images > MAX_IMAGES {
        push_err(
            &mut errors,
            "$",
            ERR_LIMIT_EXCEEDED,
            format!("total images count {total_images} exceeds limit {MAX_IMAGES}"),
        );
    }
    if total_videos > MAX_VIDEOS {
        push_err(
            &mut errors,
            "$",
            ERR_LIMIT_EXCEEDED,
            format!("total videos count {total_videos} exceeds limit {MAX_VIDEOS}"),
        );
    }

    let summary = ValidationSummary {
        guide_kind: guide.guide_kind,
        nodes: total_nodes,
        events: total_events,
        missables: total_missables,
        sections: guide.reference_sections.len(),
    };

    ValidationReport {
        ok: errors.is_empty(),
        errors,
        summary: Some(summary),
    }
}

fn validate_walkthrough(
    wt: &Walkthrough,
    errors: &mut Vec<ValidationError>,
    total_events: &mut usize,
    total_missables: &mut usize,
    total_images: &mut usize,
    total_videos: &mut usize,
) {
    let mut node_indices: HashMap<&str, usize> = HashMap::with_capacity(wt.nodes.len());
    let mut event_ids: HashSet<&str> = HashSet::new();

    // First pass: node IDs, titles, events, media.
    for (ni, node) in wt.nodes.iter().enumerate() {
        let node_path = format!("walkthrough.nodes[{ni}]");
        if validate_id(errors, &format!("{node_path}.id"), &node.id, "node id") {
            if node_indices.contains_key(node.id.as_str()) {
                push_err(
                    errors,
                    format!("{node_path}.id"),
                    ERR_DUPLICATE_ID,
                    format!("duplicate node id '{}'", node.id),
                );
            } else {
                node_indices.insert(node.id.as_str(), ni);
            }
        }
        if is_blank(&node.title) {
            push_err(
                errors,
                format!("{node_path}.title"),
                ERR_EMPTY_REQUIRED_FIELD,
                "node title must not be blank",
            );
        }

        for (ei, event) in node.events.iter().enumerate() {
            *total_events += 1;
            let event_path = format!("{node_path}.events[{ei}]");
            if validate_id(errors, &format!("{event_path}.id"), &event.id, "event id")
                && !event_ids.insert(event.id.as_str())
            {
                push_err(
                    errors,
                    format!("{event_path}.id"),
                    ERR_DUPLICATE_ID,
                    format!("duplicate event id '{}'", event.id),
                );
            }
            if is_blank(&event.title) {
                push_err(
                    errors,
                    format!("{event_path}.title"),
                    ERR_EMPTY_REQUIRED_FIELD,
                    "event title must not be blank",
                );
            }
            if event.missable {
                *total_missables += 1;
                if event
                    .action_hint
                    .as_deref()
                    .is_none_or(is_blank)
                {
                    push_err(
                        errors,
                        format!("{event_path}.action_hint"),
                        ERR_EMPTY_REQUIRED_FIELD,
                        "action_hint is required and must not be blank when missable is true",
                    );
                }
            } else if event.deadline_node_id.is_some() {
                push_err(
                    errors,
                    format!("{event_path}.deadline_node_id"),
                    ERR_INVALID_DEADLINE,
                    "deadline_node_id is only allowed when missable is true",
                );
            }

            validate_media(
                &event.images,
                &event.videos,
                &event_path,
                errors,
                total_images,
                total_videos,
            );
        }
    }

    // Second pass: edges and DAG checks.
    let node_count = wt.nodes.len();
    let mut adj: Vec<Vec<usize>> = vec![Vec::new(); node_count];
    let mut rev_adj: Vec<Vec<usize>> = vec![Vec::new(); node_count];
    let mut indegree: Vec<usize> = vec![0; node_count];
    let mut seen_edges: HashSet<(usize, usize)> = HashSet::with_capacity(wt.edges.len());

    for (i, edge) in wt.edges.iter().enumerate() {
        let edge_path = format!("walkthrough.edges[{i}]");
        let from_idx = if is_blank(&edge.from) {
            push_err(
                errors,
                format!("{edge_path}.from"),
                ERR_EMPTY_REQUIRED_FIELD,
                "edge.from must not be blank",
            );
            None
        } else if let Some(&idx) = node_indices.get(edge.from.as_str()) {
            Some(idx)
        } else {
            push_err(
                errors,
                format!("{edge_path}.from"),
                ERR_DANGLING_REFERENCE,
                format!("edge.from references unknown node id '{}'", edge.from),
            );
            None
        };

        let to_idx = if is_blank(&edge.to) {
            push_err(
                errors,
                format!("{edge_path}.to"),
                ERR_EMPTY_REQUIRED_FIELD,
                "edge.to must not be blank",
            );
            None
        } else if let Some(&idx) = node_indices.get(edge.to.as_str()) {
            Some(idx)
        } else {
            push_err(
                errors,
                format!("{edge_path}.to"),
                ERR_DANGLING_REFERENCE,
                format!("edge.to references unknown node id '{}'", edge.to),
            );
            None
        };

        if let (Some(u), Some(v)) = (from_idx, to_idx) {
            if u == v {
                push_err(
                    errors,
                    &edge_path,
                    ERR_SELF_LOOP,
                    format!("self-loop edge on node '{}'", wt.nodes[u].id),
                );
            } else if !seen_edges.insert((u, v)) {
                push_err(
                    errors,
                    &edge_path,
                    ERR_DUPLICATE_EDGE,
                    format!("duplicate edge '{}' -> '{}'", wt.nodes[u].id, wt.nodes[v].id),
                );
            } else {
                adj[u].push(v);
                rev_adj[v].push(u);
                indegree[v] += 1;
            }
        }
    }

    let order = kahn_sort(node_count, &adj, &indegree);
    let is_acyclic = order.len() == node_count;
    if !is_acyclic {
        let cycle_indices = find_cycle_nodes(&adj, &[]);
        let cycle_ids: Vec<&str> = if cycle_indices.is_empty() {
            let visited: HashSet<usize> = order.iter().copied().collect();
            (0..node_count)
                .filter(|i| !visited.contains(i))
                .map(|i| wt.nodes[i].id.as_str())
                .collect()
        } else {
            cycle_indices
                .into_iter()
                .map(|i| wt.nodes[i].id.as_str())
                .collect()
        };
        push_err(
            errors,
            "walkthrough.edges",
            ERR_CYCLE_DETECTED,
            format!("walkthrough graph contains cycle involving nodes: {}", cycle_ids.join(", ")),
        );
    }

    // Third pass: deadline references and strict DAG ancestor check.
    let mut ancestors_cache: HashMap<usize, Vec<bool>> = HashMap::new();
    for (ni, node) in wt.nodes.iter().enumerate() {
        for (ei, event) in node.events.iter().enumerate() {
            if !event.missable {
                continue;
            }
            let Some(deadline_id) = event.deadline_node_id.as_deref() else {
                continue;
            };
            let path = format!("walkthrough.nodes[{ni}].events[{ei}].deadline_node_id");
            let Some(&deadline_idx) = node_indices.get(deadline_id) else {
                push_err(
                    errors,
                    path,
                    ERR_DANGLING_REFERENCE,
                    format!("deadline_node_id references unknown node id '{deadline_id}'"),
                );
                continue;
            };
            if is_acyclic && deadline_idx != ni {
                let ancestors = ancestors_cache
                    .entry(ni)
                    .or_insert_with(|| compute_strict_ancestors(ni, &rev_adj));
                if ancestors[deadline_idx] {
                    push_err(
                        errors,
                        path,
                        ERR_INVALID_DEADLINE,
                        format!(
                            "deadline_node_id '{deadline_id}' cannot be a strict ancestor of owning node '{}'",
                            node.id
                        ),
                    );
                }
            }
        }
    }
}

fn validate_reference_sections(
    sections: &[ReferenceSection],
    errors: &mut Vec<ValidationError>,
    total_images: &mut usize,
    total_videos: &mut usize,
) {
    let mut section_ids: HashSet<&str> = HashSet::with_capacity(sections.len());
    for (si, section) in sections.iter().enumerate() {
        let sec_path = format!("reference_sections[{si}]");
        if validate_id(errors, &format!("{sec_path}.id"), &section.id, "section id")
            && !section_ids.insert(section.id.as_str())
        {
            push_err(
                errors,
                format!("{sec_path}.id"),
                ERR_DUPLICATE_ID,
                format!("duplicate section id '{}'", section.id),
            );
        }
        if is_blank(&section.title) {
            push_err(
                errors,
                format!("{sec_path}.title"),
                ERR_EMPTY_REQUIRED_FIELD,
                "section title must not be blank",
            );
        }
        if section.items.is_empty() {
            push_err(
                errors,
                format!("{sec_path}.items"),
                ERR_EMPTY_REQUIRED_FIELD,
                "section items must not be empty",
            );
            continue;
        }
        for (ii, item) in section.items.iter().enumerate() {
            let item_path = format!("{sec_path}.items[{ii}]");
            if is_blank(&item.title) {
                push_err(
                    errors,
                    format!("{item_path}.title"),
                    ERR_EMPTY_REQUIRED_FIELD,
                    "reference item title must not be blank",
                );
            }
            if is_blank(&item.body) {
                push_err(
                    errors,
                    format!("{item_path}.body"),
                    ERR_EMPTY_REQUIRED_FIELD,
                    "reference item body must not be blank",
                );
            }
            validate_media(
                &item.images,
                &item.videos,
                &item_path,
                errors,
                total_images,
                total_videos,
            );
        }
    }
}

fn validate_media(
    images: &[MediaImage],
    videos: &[MediaVideo],
    owner_path: &str,
    errors: &mut Vec<ValidationError>,
    total_images: &mut usize,
    total_videos: &mut usize,
) {
    for (i, image) in images.iter().enumerate() {
        *total_images += 1;
        let path = format!("{owner_path}.images[{i}]");
        if is_blank(&image.url) {
            push_err(
                errors,
                format!("{path}.url"),
                ERR_EMPTY_REQUIRED_FIELD,
                "image url must not be blank",
            );
        } else if let Err(reason) = validate_http_url(&image.url, true) {
            push_err(errors, format!("{path}.url"), ERR_INVALID_URL, reason);
        }
        if is_blank(&image.caption) {
            push_err(
                errors,
                format!("{path}.caption"),
                ERR_EMPTY_REQUIRED_FIELD,
                "image caption must not be blank",
            );
        }
        if let Some(src) = image.source_page_url.as_deref()
            && let Err(reason) = validate_http_url(src, false)
        {
            push_err(
                errors,
                format!("{path}.source_page_url"),
                ERR_INVALID_URL,
                reason,
            );
        }
    }

    for (i, video) in videos.iter().enumerate() {
        *total_videos += 1;
        let path = format!("{owner_path}.videos[{i}]");
        if is_blank(&video.title) {
            push_err(
                errors,
                format!("{path}.title"),
                ERR_EMPTY_REQUIRED_FIELD,
                "video title must not be blank",
            );
        }
        if is_blank(&video.url) {
            push_err(
                errors,
                format!("{path}.url"),
                ERR_EMPTY_REQUIRED_FIELD,
                "video url must not be blank",
            );
        } else if let Err(reason) = validate_http_url(&video.url, false) {
            push_err(errors, format!("{path}.url"), ERR_INVALID_URL, reason);
        }
    }
}

// ---------------------------------------------------------------------------
// Static URL whitelist (pure std, offline deterministic)
// ---------------------------------------------------------------------------

fn validate_http_url(raw: &str, image_mode: bool) -> Result<(), String> {
    if raw.is_empty() {
        return Err("url must not be empty".to_owned());
    }
    if raw.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err("url must not contain whitespace or control characters".to_owned());
    }

    let Some((scheme, rest)) = raw.split_once("://") else {
        return Err("url must include a valid http(s):// scheme".to_owned());
    };

    if image_mode {
        if !scheme.eq_ignore_ascii_case("https") {
            return Err(format!("image url scheme '{scheme}' is not allowed; only https:// is permitted"));
        }
    } else if !scheme.eq_ignore_ascii_case("http") && !scheme.eq_ignore_ascii_case("https") {
        return Err(format!("url scheme '{scheme}' is not allowed; only http:// or https:// is permitted"));
    }

    let authority_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let authority = &rest[..authority_end];
    if authority.is_empty() {
        return Err("url authority/host must not be empty".to_owned());
    }
    if authority.contains('@') {
        return Err("url authority must not contain credentials or '@'".to_owned());
    }
    if authority.contains('\\') {
        return Err("url authority must not contain '\\'".to_owned());
    }

    let (host, is_bracketed_v6) = parse_authority_host(authority)?;
    if host.is_empty() {
        return Err("url host must not be empty".to_owned());
    }
    if host.contains('%') {
        return Err("url host must not contain percent-encoding or zone identifiers".to_owned());
    }

    if image_mode {
        check_public_image_host(host, is_bracketed_v6)?;
    }

    Ok(())
}

fn parse_authority_host(authority: &str) -> Result<(&str, bool), String> {
    if let Some(after_open) = authority.strip_prefix('[') {
        let Some((host, after_close)) = after_open.split_once(']') else {
            return Err("unclosed IPv6 literal bracket in url authority".to_owned());
        };
        if host.is_empty() || host.parse::<Ipv6Addr>().is_err() {
            return Err(format!("invalid IPv6 literal '[{host}]' in url authority"));
        }
        if !after_close.is_empty() {
            let Some(port) = after_close.strip_prefix(':') else {
                return Err("unexpected characters after IPv6 literal in url authority".to_owned());
            };
            validate_port(port)?;
        }
        Ok((host, true))
    } else {
        if authority.contains('[') || authority.contains(']') {
            return Err("unexpected bracket in url authority".to_owned());
        }
        if let Some((host, port)) = authority.split_once(':') {
            if port.contains(':') {
                return Err("IPv6 literals in url authority must be enclosed in brackets".to_owned());
            }
            validate_port(port)?;
            Ok((host, false))
        } else {
            Ok((authority, false))
        }
    }
}

fn validate_port(port: &str) -> Result<(), String> {
    if port.is_empty() || !port.bytes().all(|b| b.is_ascii_digit()) {
        return Err(format!("invalid port '{port}' in url authority"));
    }
    match port.parse::<u16>() {
        Ok(p) if p > 0 => Ok(()),
        _ => Err(format!("port '{port}' out of range 1..=65535")),
    }
}

fn check_public_image_host(host: &str, is_bracketed_v6: bool) -> Result<(), String> {
    if is_bracketed_v6 {
        let ip = host
            .parse::<Ipv6Addr>()
            .map_err(|_| format!("invalid IPv6 host '[{host}]'"))?;
        if is_forbidden_ipv6(ip) {
            return Err(format!("image url IPv6 host '[{host}]' is not publicly routable"));
        }
        return Ok(());
    }

    let lower = host.to_ascii_lowercase();
    let trimmed = lower.trim_end_matches('.');
    if trimmed.is_empty() {
        return Err("image url host must not be empty".to_owned());
    }
    if trimmed == "localhost" || trimmed.ends_with(".localhost") {
        return Err(format!("image url host '{host}' is not allowed"));
    }
    if let Ok(ip) = trimmed.parse::<Ipv4Addr>() {
        if is_forbidden_ipv4(ip) {
            return Err(format!("image url IPv4 host '{host}' is not publicly routable"));
        }
        return Ok(());
    }
    if looks_like_noncanonical_ipv4(trimmed) {
        return Err(format!("image url host '{host}' uses disallowed numeric IP notation"));
    }
    Ok(())
}

fn looks_like_noncanonical_ipv4(host: &str) -> bool {
    let parts: Vec<&str> = host.split('.').collect();
    if parts.is_empty() || parts.len() > 4 {
        return false;
    }
    parts.iter().all(|part| {
        if part.is_empty() {
            return false;
        }
        if let Some(hex) = part.strip_prefix("0x").or_else(|| part.strip_prefix("0X")) {
            !hex.is_empty() && hex.bytes().all(|b| b.is_ascii_hexdigit())
        } else {
            part.bytes().all(|b| b.is_ascii_digit())
        }
    })
}

fn is_forbidden_ipv4(ip: Ipv4Addr) -> bool {
    let [a, b, c, _d] = ip.octets();
    ip.is_loopback()
        || ip.is_private()
        || ip.is_link_local()
        || ip.is_broadcast()
        || ip.is_multicast()
        || a == 0
        || (a == 100 && (64..=127).contains(&b))
        || (a == 192 && b == 0 && c == 0)
        || (a == 198 && (18..=19).contains(&b))
        || a >= 240
}

fn is_forbidden_ipv6(ip: Ipv6Addr) -> bool {
    let segs = ip.segments();
    if ip.is_loopback() || ip.is_unspecified() || ip.is_multicast() {
        return true;
    }
    // Unique local addresses (fc00::/7)
    if (segs[0] & 0xfe00) == 0xfc00 {
        return true;
    }
    // Link-local unicast addresses (fe80::/10)
    if (segs[0] & 0xffc0) == 0xfe80 {
        return true;
    }
    // IPv4-mapped (::ffff:a.b.c.d)
    if let Some(v4) = ip.to_ipv4_mapped() {
        return is_forbidden_ipv4(v4);
    }
    // Deprecated IPv4-compatible (::a.b.c.d)
    if segs[0..6] == [0; 6] {
        let [_, _, _, _, _, _, hi, lo] = segs;
        let v4 = Ipv4Addr::new((hi >> 8) as u8, hi as u8, (lo >> 8) as u8, lo as u8);
        return is_forbidden_ipv4(v4);
    }
    false
}

// ---------------------------------------------------------------------------
// DAG / topological sort helpers
// ---------------------------------------------------------------------------

fn build_graph(walkthrough: &Walkthrough) -> (Vec<Vec<usize>>, Vec<usize>, Vec<bool>) {
    let node_count = walkthrough.nodes.len();
    let mut node_indices: HashMap<&str, usize> = HashMap::with_capacity(node_count);
    for (i, node) in walkthrough.nodes.iter().enumerate() {
        node_indices.entry(node.id.as_str()).or_insert(i);
    }

    let mut adj: Vec<Vec<usize>> = vec![Vec::new(); node_count];
    let mut indegree: Vec<usize> = vec![0; node_count];
    let mut self_loops: Vec<bool> = vec![false; node_count];
    let mut seen_edges: HashSet<(usize, usize)> = HashSet::with_capacity(walkthrough.edges.len());

    for edge in &walkthrough.edges {
        let (Some(&u), Some(&v)) = (
            node_indices.get(edge.from.as_str()),
            node_indices.get(edge.to.as_str()),
        ) else {
            continue;
        };
        if u == v {
            self_loops[u] = true;
            continue;
        }
        if seen_edges.insert((u, v)) {
            adj[u].push(v);
            indegree[v] += 1;
        }
    }

    (adj, indegree, self_loops)
}

fn kahn_sort(node_count: usize, adj: &[Vec<usize>], indegree_init: &[usize]) -> Vec<usize> {
    let mut indegree = indegree_init.to_vec();
    let mut heap: BinaryHeap<Reverse<usize>> = BinaryHeap::new();
    for (idx, &deg) in indegree.iter().enumerate() {
        if deg == 0 {
            heap.push(Reverse(idx));
        }
    }

    let mut order = Vec::with_capacity(node_count);
    while let Some(Reverse(u)) = heap.pop() {
        order.push(u);
        for &v in &adj[u] {
            indegree[v] -= 1;
            if indegree[v] == 0 {
                heap.push(Reverse(v));
            }
        }
    }
    order
}

/// Finds exact nodes belonging to directed cycles (SCC size >= 2 or marked self-loops),
/// returned sorted by original node index.
fn find_cycle_nodes(adj: &[Vec<usize>], self_loops: &[bool]) -> Vec<usize> {
    struct Tarjan<'a> {
        adj: &'a [Vec<usize>],
        next_index: usize,
        index: Vec<Option<usize>>,
        lowlink: Vec<usize>,
        on_stack: Vec<bool>,
        stack: Vec<usize>,
        in_cycle: Vec<bool>,
    }

    impl Tarjan<'_> {
        fn run(&mut self) {
            for start in 0..self.adj.len() {
                if self.index[start].is_none() {
                    self.visit_iterative(start);
                }
            }
        }

        fn visit_iterative(&mut self, start: usize) {
            let mut call_stack: Vec<(usize, usize)> = vec![(start, 0)];
            self.index[start] = Some(self.next_index);
            self.lowlink[start] = self.next_index;
            self.next_index += 1;
            self.stack.push(start);
            self.on_stack[start] = true;

            while let Some((v, edge_pos)) = call_stack.last_mut() {
                let v = *v;
                if *edge_pos < self.adj[v].len() {
                    let w = self.adj[v][*edge_pos];
                    *edge_pos += 1;
                    if self.index[w].is_none() {
                        self.index[w] = Some(self.next_index);
                        self.lowlink[w] = self.next_index;
                        self.next_index += 1;
                        self.stack.push(w);
                        self.on_stack[w] = true;
                        call_stack.push((w, 0));
                    } else if self.on_stack[w] {
                        let w_idx = self.index[w].unwrap();
                        if w_idx < self.lowlink[v] {
                            self.lowlink[v] = w_idx;
                        }
                    }
                } else {
                    call_stack.pop();
                    if let Some(&(parent, _)) = call_stack.last()
                        && self.lowlink[v] < self.lowlink[parent]
                    {
                        self.lowlink[parent] = self.lowlink[v];
                    }
                    if Some(self.lowlink[v]) == self.index[v] {
                        let mut component = Vec::new();
                        while let Some(w) = self.stack.pop() {
                            self.on_stack[w] = false;
                            component.push(w);
                            if w == v {
                                break;
                            }
                        }
                        if component.len() > 1 {
                            for node in component {
                                self.in_cycle[node] = true;
                            }
                        }
                    }
                }
            }
        }
    }

    let n = adj.len();
    let mut in_cycle = vec![false; n];
    for (i, &is_self) in self_loops.iter().enumerate() {
        if is_self {
            in_cycle[i] = true;
        }
    }

    let mut tarjan = Tarjan {
        adj,
        next_index: 0,
        index: vec![None; n],
        lowlink: vec![0; n],
        on_stack: vec![false; n],
        stack: Vec::new(),
        in_cycle,
    };
    tarjan.run();

    tarjan
        .in_cycle
        .into_iter()
        .enumerate()
        .filter_map(|(i, yes)| yes.then_some(i))
        .collect()
}

fn compute_strict_ancestors(target: usize, rev_adj: &[Vec<usize>]) -> Vec<bool> {
    let mut visited = vec![false; rev_adj.len()];
    let mut stack = rev_adj[target].clone();
    while let Some(u) = stack.pop() {
        if u == target || visited[u] {
            continue;
        }
        visited[u] = true;
        stack.extend_from_slice(&rev_adj[u]);
    }
    visited
}

pub fn topological_order(walkthrough: &Walkthrough) -> Result<Vec<usize>, Vec<String>> {
    let (adj, indegree, self_loops) = build_graph(walkthrough);
    let has_self_loop = self_loops.iter().any(|&b| b);
    let order = kahn_sort(walkthrough.nodes.len(), &adj, &indegree);
    if !has_self_loop && order.len() == walkthrough.nodes.len() {
        Ok(order)
    } else {
        let cycle_indices = find_cycle_nodes(&adj, &self_loops);
        let ids = cycle_indices
            .into_iter()
            .map(|i| walkthrough.nodes[i].id.clone())
            .collect();
        Err(ids)
    }
}

// ---------------------------------------------------------------------------
// State machine, projection & reconciliation
// ---------------------------------------------------------------------------

pub fn derive_node_status(node: &GuideNode, progress: &GuideProgress) -> NodeStatus {
    if node.events.is_empty() {
        return progress
            .nodes
            .get(&node.id)
            .copied()
            .unwrap_or(NodeStatus::NotStarted);
    }

    let mut all_pending = true;
    let mut any_pending = false;
    for event in &node.events {
        let status = progress
            .events
            .get(&event.id)
            .copied()
            .unwrap_or(EventStatus::Pending);
        if status == EventStatus::Pending {
            any_pending = true;
        } else {
            all_pending = false;
        }
    }

    if all_pending {
        NodeStatus::NotStarted
    } else if !any_pending {
        NodeStatus::Completed
    } else {
        NodeStatus::InProgress
    }
}

pub fn project_summary(guide: &Guide, progress: &GuideProgress) -> (u32, u32) {
    if guide.guide_kind != GuideKind::Walkthrough {
        return (0, 0);
    }
    let Some(wt) = &guide.walkthrough else {
        return (0, 0);
    };
    let total = wt.nodes.len() as u32;
    let completed = wt
        .nodes
        .iter()
        .filter(|node| derive_node_status(node, progress) == NodeStatus::Completed)
        .count() as u32;
    (total, completed)
}

pub fn completion_percent(completed: u32, total: u32) -> u32 {
    if total == 0 {
        0
    } else {
        ((u64::from(completed) * 100) / u64::from(total)) as u32
    }
}

pub fn set_event_status(
    guide: &Guide,
    progress: &mut GuideProgress,
    event_id: &str,
    status: EventStatus,
) -> Result<(), GuideError> {
    let exists = guide
        .walkthrough
        .as_ref()
        .is_some_and(|wt| {
            wt.nodes
                .iter()
                .any(|node| node.events.iter().any(|ev| ev.id == event_id))
        });
    if !exists {
        return Err(GuideError::StaleGuide(format!(
            "event '{event_id}' not found in current guide"
        )));
    }
    match status {
        EventStatus::Pending => {
            progress.events.remove(event_id);
        }
        EventStatus::Completed | EventStatus::Missed => {
            progress.events.insert(event_id.to_owned(), status);
        }
    }
    Ok(())
}

pub fn complete_node(
    guide: &Guide,
    progress: &mut GuideProgress,
    node_id: &str,
) -> Result<(), GuideError> {
    let Some(node) = guide
        .walkthrough
        .as_ref()
        .and_then(|wt| wt.nodes.iter().find(|n| n.id == node_id))
    else {
        return Err(GuideError::StaleGuide(format!(
            "node '{node_id}' not found in current guide"
        )));
    };

    if node.events.is_empty() {
        progress
            .nodes
            .insert(node.id.clone(), NodeStatus::Completed);
    } else {
        for event in &node.events {
            let current = progress
                .events
                .get(&event.id)
                .copied()
                .unwrap_or(EventStatus::Pending);
            if current == EventStatus::Pending {
                progress
                    .events
                    .insert(event.id.clone(), EventStatus::Completed);
            }
        }
    }
    Ok(())
}

pub fn set_zero_event_node_status(
    guide: &Guide,
    progress: &mut GuideProgress,
    node_id: &str,
    status: NodeStatus,
) -> Result<(), GuideError> {
    let Some(node) = guide
        .walkthrough
        .as_ref()
        .and_then(|wt| wt.nodes.iter().find(|n| n.id == node_id))
    else {
        return Err(GuideError::StaleGuide(format!(
            "node '{node_id}' not found in current guide"
        )));
    };

    if !node.events.is_empty() {
        return Err(GuideError::InvalidOperation(format!(
            "node '{node_id}' has events; its status is derived from events"
        )));
    }

    match status {
        NodeStatus::NotStarted => {
            progress.nodes.remove(node_id);
        }
        NodeStatus::InProgress | NodeStatus::Completed => {
            progress.nodes.insert(node_id.to_owned(), status);
        }
    }
    Ok(())
}

pub fn reset_progress(progress: &mut GuideProgress) {
    progress.schema_version = SCHEMA_VERSION;
    progress.nodes.clear();
    progress.events.clear();
}

pub fn reconcile_progress(
    old_guide: &Guide,
    old_progress: &GuideProgress,
    new_guide: &Guide,
) -> ProgressReconciliation {
    let old_nodes: &[GuideNode] = old_guide
        .walkthrough
        .as_ref()
        .map_or(&[], |wt| wt.nodes.as_slice());
    let new_nodes: &[GuideNode] = new_guide
        .walkthrough
        .as_ref()
        .map_or(&[], |wt| wt.nodes.as_slice());

    let old_node_ids: HashSet<&str> = old_nodes.iter().map(|n| n.id.as_str()).collect();
    let new_node_ids: HashSet<&str> = new_nodes.iter().map(|n| n.id.as_str()).collect();
    let new_event_ids: HashSet<&str> = new_nodes
        .iter()
        .flat_map(|n| n.events.iter().map(|e| e.id.as_str()))
        .collect();

    let mut matched_nodes = 0usize;
    let mut added_nodes = 0usize;
    for node in new_nodes {
        if old_node_ids.contains(node.id.as_str()) {
            matched_nodes += 1;
        } else {
            added_nodes += 1;
        }
    }

    let mut removed_completed_node_ids = Vec::new();
    let mut removed_completed_event_ids = Vec::new();
    for node in old_nodes {
        if !new_node_ids.contains(node.id.as_str())
            && derive_node_status(node, old_progress) == NodeStatus::Completed
        {
            removed_completed_node_ids.push(node.id.clone());
        }
        for event in &node.events {
            if !new_event_ids.contains(event.id.as_str())
                && old_progress.events.get(&event.id) == Some(&EventStatus::Completed)
            {
                removed_completed_event_ids.push(event.id.clone());
            }
        }
    }

    removed_completed_node_ids.sort();
    removed_completed_event_ids.sort();

    ProgressReconciliation {
        matched_nodes,
        added_nodes,
        removed_completed_nodes: removed_completed_node_ids.len(),
        removed_completed_events: removed_completed_event_ids.len(),
        removed_completed_node_ids,
        removed_completed_event_ids,
        kind_changed: old_guide.guide_kind != new_guide.guide_kind,
    }
}

pub fn build_guide_view(guide: &Guide, progress: &GuideProgress) -> GuideView {
    let (total_nodes, completed_nodes) = project_summary(guide, progress);
    let pct = completion_percent(completed_nodes, total_nodes);

    let nodes = if guide.guide_kind == GuideKind::Walkthrough {
        if let Some(wt) = &guide.walkthrough {
            build_node_views(wt, progress)
        } else {
            Vec::new()
        }
    } else {
        Vec::new()
    };

    GuideView {
        schema_version: guide.schema_version,
        guide_kind: guide.guide_kind,
        meta: guide.meta.clone(),
        references: guide.references.clone(),
        total_nodes,
        completed_nodes,
        completion_percent: pct,
        nodes,
        reference_sections: guide.reference_sections.clone(),
    }
}

fn build_node_views(wt: &Walkthrough, progress: &GuideProgress) -> Vec<GuideNodeView> {
    let order = topological_order(wt).unwrap_or_else(|_| (0..wt.nodes.len()).collect());
    let mut node_indices: HashMap<&str, usize> = HashMap::with_capacity(wt.nodes.len());
    for (i, node) in wt.nodes.iter().enumerate() {
        node_indices.entry(node.id.as_str()).or_insert(i);
    }

    let mut topo_rank = vec![0usize; wt.nodes.len()];
    for (rank, &idx) in order.iter().enumerate() {
        topo_rank[idx] = rank;
    }

    let mut predecessors: Vec<Vec<usize>> = vec![Vec::new(); wt.nodes.len()];
    let mut successors: Vec<Vec<usize>> = vec![Vec::new(); wt.nodes.len()];
    let mut seen_edges: HashSet<(usize, usize)> = HashSet::with_capacity(wt.edges.len());
    for edge in &wt.edges {
        let (Some(&u), Some(&v)) = (
            node_indices.get(edge.from.as_str()),
            node_indices.get(edge.to.as_str()),
        ) else {
            continue;
        };
        if u != v && seen_edges.insert((u, v)) {
            successors[u].push(v);
            predecessors[v].push(u);
        }
    }
    for list in &mut predecessors {
        list.sort_by_key(|&idx| topo_rank[idx]);
    }
    for list in &mut successors {
        list.sort_by_key(|&idx| topo_rank[idx]);
    }

    let mut reminders_by_node: Vec<Vec<DeadlineReminderView>> = vec![Vec::new(); wt.nodes.len()];
    for &idx in &order {
        let node = &wt.nodes[idx];
        for event in &node.events {
            if !event.missable {
                continue;
            }
            let status = progress
                .events
                .get(&event.id)
                .copied()
                .unwrap_or(EventStatus::Pending);
            if status != EventStatus::Pending {
                continue;
            }
            let Some(deadline_id) = event.deadline_node_id.as_deref() else {
                continue;
            };
            if let Some(&deadline_idx) = node_indices.get(deadline_id) {
                reminders_by_node[deadline_idx].push(DeadlineReminderView {
                    event_id: event.id.clone(),
                    event_title: event.title.clone(),
                    owner_node_id: node.id.clone(),
                    owner_node_title: node.title.clone(),
                    action_hint: event.action_hint.clone(),
                    spoiler_reason: event.spoiler_reason.clone(),
                });
            }
        }
    }

    order
        .into_iter()
        .map(|idx| {
            let node = &wt.nodes[idx];
            let mut missed_count = 0u32;
            let mut missable_pending_count = 0u32;
            let events = node
                .events
                .iter()
                .map(|event| {
                    let status = progress
                        .events
                        .get(&event.id)
                        .copied()
                        .unwrap_or(EventStatus::Pending);
                    if status == EventStatus::Missed {
                        missed_count += 1;
                    }
                    if event.missable && status == EventStatus::Pending {
                        missable_pending_count += 1;
                    }
                    GuideEventView {
                        id: event.id.clone(),
                        title: event.title.clone(),
                        status,
                        missable: event.missable,
                        deadline_node_id: event.deadline_node_id.clone(),
                        action_hint: event.action_hint.clone(),
                        spoiler_reason: event.spoiler_reason.clone(),
                        images: event.images.clone(),
                        videos: event.videos.clone(),
                    }
                })
                .collect();

            GuideNodeView {
                id: node.id.clone(),
                chapter: node.chapter.clone(),
                branch: node.branch.clone(),
                title: node.title.clone(),
                summary: node.summary.clone(),
                status: derive_node_status(node, progress),
                has_events: !node.events.is_empty(),
                missed_count,
                missable_pending_count,
                predecessors: predecessors[idx]
                    .iter()
                    .map(|&p| wt.nodes[p].id.clone())
                    .collect(),
                successors: successors[idx]
                    .iter()
                    .map(|&s| wt.nodes[s].id.clone())
                    .collect(),
                events,
                deadline_reminders: std::mem::take(&mut reminders_by_node[idx]),
            }
        })
        .collect()
}

// ---------------------------------------------------------------------------
// Unit tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn minimal_walkthrough_value() -> serde_json::Value {
        json!({
            "schema_version": 1,
            "guide_kind": "walkthrough",
            "meta": {
                "title": "Test Walkthrough"
            },
            "references": [
                { "title": "Wiki", "url": "https://example.com/wiki" }
            ],
            "walkthrough": {
                "nodes": [
                    {
                        "id": "ch1_start",
                        "title": "Start",
                        "events": [
                            {
                                "id": "evt_intro",
                                "title": "Press <Enter> when HP < 50%",
                                "missable": true,
                                "deadline_node_id": "ch1_gate",
                                "action_hint": "Talk to NPC before gate",
                                "spoiler_reason": "Unlocks secret ally"
                            }
                        ]
                    },
                    {
                        "id": "ch1_gate",
                        "title": "Gate"
                    }
                ],
                "edges": [
                    { "from": "ch1_start", "to": "ch1_gate", "label": "main" }
                ]
            }
        })
    }

    fn minimal_reference_value() -> serde_json::Value {
        json!({
            "schema_version": 1,
            "guide_kind": "reference",
            "meta": {
                "title": "Fighting Guide"
            },
            "references": [
                { "title": "Dustloop", "url": "http://example.com/dustloop" }
            ],
            "reference_sections": [
                {
                    "id": "sec_basics",
                    "title": "Basics",
                    "items": [
                        {
                            "title": "Frame trap",
                            "body": "Use 2K > 2D when meter < 50%."
                        }
                    ]
                }
            ]
        })
    }

    fn assert_has_error(report: &ValidationReport, code: &str) {
        assert!(!report.ok, "expected error '{code}', but validation passed");
        assert!(
            report.errors.iter().any(|e| e.code == code),
            "expected error '{code}', got: {:?}",
            report.errors
        );
    }

    fn validate_value(value: &serde_json::Value) -> ValidationReport {
        let bytes = serde_json::to_vec(value).unwrap();
        validate_json(&bytes)
    }

    #[test]
    fn accepts_minimal_walkthrough_and_reference_with_angle_brackets() {
        let wt_report = validate_value(&minimal_walkthrough_value());
        assert!(wt_report.ok, "unexpected errors: {:?}", wt_report.errors);
        assert_eq!(
            wt_report.summary,
            Some(ValidationSummary {
                guide_kind: GuideKind::Walkthrough,
                nodes: 2,
                events: 1,
                missables: 1,
                sections: 0,
            })
        );

        let ref_report = validate_value(&minimal_reference_value());
        assert!(ref_report.ok, "unexpected errors: {:?}", ref_report.errors);
        assert_eq!(
            ref_report.summary,
            Some(ValidationSummary {
                guide_kind: GuideKind::Reference,
                nodes: 0,
                events: 0,
                missables: 0,
                sections: 1,
            })
        );

        // Explicit null walkthrough is allowed for reference guides.
        let mut ref_null = minimal_reference_value();
        ref_null["walkthrough"] = serde_json::Value::Null;
        assert!(validate_value(&ref_null).ok);
    }

    #[test]
    fn rejects_oversized_file_invalid_utf8_unknown_field_and_bad_schema_version() {
        let oversized = vec![b' '; MAX_FILE_BYTES + 1];
        let report = validate_json(&oversized);
        assert_has_error(&report, ERR_FILE_TOO_LARGE);
        assert!(report.summary.is_none());

        let bad_utf8 = [0xff, 0xfe, 0xfd];
        assert_has_error(&validate_json(&bad_utf8), ERR_INVALID_JSON);

        let mut unknown = minimal_walkthrough_value();
        unknown["extra"] = json!(true);
        assert_has_error(&validate_value(&unknown), ERR_INVALID_JSON);

        let mut nested_unknown = minimal_walkthrough_value();
        nested_unknown["walkthrough"]["nodes"][0]["unexpected"] = json!("x");
        assert_has_error(&validate_value(&nested_unknown), ERR_INVALID_JSON);

        let mut bad_ver = minimal_walkthrough_value();
        bad_ver["schema_version"] = json!(2);
        let report = validate_value(&bad_ver);
        assert_has_error(&report, ERR_UNSUPPORTED_SCHEMA_VERSION);
        assert!(report.summary.is_some());
    }

    #[test]
    fn enforces_kind_specific_and_required_non_blank_rules() {
        let mut wt_missing = minimal_walkthrough_value();
        wt_missing.as_object_mut().unwrap().remove("walkthrough");
        assert_has_error(&validate_value(&wt_missing), ERR_EMPTY_REQUIRED_FIELD);

        let mut wt_empty_nodes = minimal_walkthrough_value();
        wt_empty_nodes["walkthrough"]["nodes"] = json!([]);
        assert_has_error(&validate_value(&wt_empty_nodes), ERR_EMPTY_REQUIRED_FIELD);

        let mut ref_with_wt = minimal_reference_value();
        ref_with_wt["walkthrough"] = json!({ "nodes": [{ "id": "n1", "title": "N" }] });
        assert_has_error(&validate_value(&ref_with_wt), ERR_INVALID_FIELD);

        let mut ref_empty_sec = minimal_reference_value();
        ref_empty_sec["reference_sections"] = json!([]);
        assert_has_error(&validate_value(&ref_empty_sec), ERR_EMPTY_REQUIRED_FIELD);

        let mut ref_empty_items = minimal_reference_value();
        ref_empty_items["reference_sections"][0]["items"] = json!([]);
        assert_has_error(&validate_value(&ref_empty_items), ERR_EMPTY_REQUIRED_FIELD);

        let mut blank_refs = minimal_walkthrough_value();
        blank_refs["references"] = json!([]);
        assert_has_error(&validate_value(&blank_refs), ERR_EMPTY_REQUIRED_FIELD);

        let mut blank_title = minimal_walkthrough_value();
        blank_title["meta"]["title"] = json!("   ");
        assert_has_error(&validate_value(&blank_title), ERR_EMPTY_REQUIRED_FIELD);

        let mut blank_hint = minimal_walkthrough_value();
        blank_hint["walkthrough"]["nodes"][0]["events"][0]["action_hint"] = json!("  ");
        assert_has_error(&validate_value(&blank_hint), ERR_EMPTY_REQUIRED_FIELD);

        let mut non_missable_deadline = minimal_walkthrough_value();
        non_missable_deadline["walkthrough"]["nodes"][0]["events"][0]["missable"] = json!(false);
        assert_has_error(&validate_value(&non_missable_deadline), ERR_INVALID_DEADLINE);

        let mut blank_img_caption = minimal_walkthrough_value();
        blank_img_caption["walkthrough"]["nodes"][0]["events"][0]["images"] = json!([
            { "url": "https://cdn.example.com/a.png", "caption": " " }
        ]);
        assert_has_error(&validate_value(&blank_img_caption), ERR_EMPTY_REQUIRED_FIELD);

        let mut blank_item_body = minimal_reference_value();
        blank_item_body["reference_sections"][0]["items"][0]["body"] = json!("\t\n");
        assert_has_error(&validate_value(&blank_item_body), ERR_EMPTY_REQUIRED_FIELD);
    }

    #[test]
    fn validates_ascii_slug_ids_and_per_namespace_uniqueness() {
        for bad_id in ["a", "_start", "-start", "Upper", "has space", "中文id", &"a".repeat(65)] {
            let mut v = minimal_walkthrough_value();
            v["walkthrough"]["nodes"][1]["id"] = json!(bad_id);
            v["walkthrough"]["edges"][0]["to"] = json!(bad_id);
            v["walkthrough"]["nodes"][0]["events"][0]["deadline_node_id"] = json!(bad_id);
            assert_has_error(&validate_value(&v), ERR_INVALID_ID);
        }

        // Duplicate node ID.
        let mut dup_node = minimal_walkthrough_value();
        dup_node["walkthrough"]["nodes"][1]["id"] = json!("ch1_start");
        assert_has_error(&validate_value(&dup_node), ERR_DUPLICATE_ID);

        // Duplicate event ID across different nodes.
        let mut dup_event = minimal_walkthrough_value();
        dup_event["walkthrough"]["nodes"][1]["events"] = json!([
            { "id": "evt_intro", "title": "Dup event" }
        ]);
        assert_has_error(&validate_value(&dup_event), ERR_DUPLICATE_ID);

        // Duplicate section ID.
        let mut dup_sec = minimal_reference_value();
        dup_sec["reference_sections"].as_array_mut().unwrap().push(json!({
            "id": "sec_basics",
            "title": "Second",
            "items": [{ "title": "Item", "body": "Body" }]
        }));
        assert_has_error(&validate_value(&dup_sec), ERR_DUPLICATE_ID);

        // Same ID across DIFFERENT namespaces (node, event, section) is allowed.
        let mut same_across_ns = json!({
            "schema_version": 1,
            "guide_kind": "walkthrough",
            "meta": { "title": "Namespaces" },
            "references": [{ "title": "Ref", "url": "https://example.com" }],
            "walkthrough": {
                "nodes": [{
                    "id": "shared_01",
                    "title": "Node",
                    "events": [{ "id": "shared_01", "title": "Event" }]
                }],
                "edges": []
            },
            "reference_sections": [{
                "id": "shared_01",
                "title": "Section",
                "items": [{ "title": "Tip", "body": "Body" }]
            }]
        });
        assert!(validate_value(&same_across_ns).ok);

        // Exact boundary lengths 2 and 64 are allowed.
        let id64 = format!("0{}", "a".repeat(63));
        same_across_ns["walkthrough"]["nodes"][0]["id"] = json!(id64);
        same_across_ns["walkthrough"]["nodes"][0]["events"][0]["id"] = json!("a9");
        assert!(validate_value(&same_across_ns).ok);
    }

    #[test]
    fn enforces_element_limits() {
        // Nodes > 500
        let nodes: Vec<_> = (0..=MAX_NODES)
            .map(|i| json!({ "id": format!("n_{i}"), "title": "N" }))
            .collect();
        let mut too_many_nodes = minimal_walkthrough_value();
        too_many_nodes["walkthrough"] = json!({ "nodes": nodes, "edges": [] });
        assert_has_error(&validate_value(&too_many_nodes), ERR_LIMIT_EXCEEDED);

        // Edges > 2000 (use valid distinct DAG edges i -> j where i < j)
        let nodes: Vec<_> = (0..100)
            .map(|i| json!({ "id": format!("n_{i}"), "title": "N" }))
            .collect();
        let mut edges = Vec::new();
        'outer: for i in 0..100 {
            for j in (i + 1)..100 {
                edges.push(json!({ "from": format!("n_{i}"), "to": format!("n_{j}") }));
                if edges.len() > MAX_EDGES {
                    break 'outer;
                }
            }
        }
        let mut too_many_edges = minimal_walkthrough_value();
        too_many_edges["walkthrough"] = json!({ "nodes": nodes, "edges": edges });
        assert_has_error(&validate_value(&too_many_edges), ERR_LIMIT_EXCEEDED);

        // Events > 5000
        let events: Vec<_> = (0..=MAX_EVENTS)
            .map(|i| json!({ "id": format!("e_{i}"), "title": "E" }))
            .collect();
        let mut too_many_events = minimal_walkthrough_value();
        too_many_events["walkthrough"] = json!({
            "nodes": [{ "id": "n_0", "title": "N", "events": events }],
            "edges": []
        });
        assert_has_error(&validate_value(&too_many_events), ERR_LIMIT_EXCEEDED);

        // Images > 500 combined across walkthrough events and reference sections
        let wt_imgs: Vec<_> = (0..300)
            .map(|i| json!({ "url": format!("https://cdn.example.com/{i}.png"), "caption": "c" }))
            .collect();
        let ref_imgs: Vec<_> = (0..201)
            .map(|i| json!({ "url": format!("https://cdn.example.com/r{i}.png"), "caption": "c" }))
            .collect();
        let mut too_many_images = minimal_walkthrough_value();
        too_many_images["walkthrough"]["nodes"][0]["events"][0]["images"] = json!(wt_imgs);
        too_many_images["reference_sections"] = json!([{
            "id": "sec_img",
            "title": "Images",
            "items": [{ "title": "T", "body": "B", "images": ref_imgs }]
        }]);
        assert_has_error(&validate_value(&too_many_images), ERR_LIMIT_EXCEEDED);

        // Videos > 500 combined
        let wt_vids: Vec<_> = (0..251)
            .map(|i| json!({ "title": "V", "url": format!("https://video.example.com/{i}") }))
            .collect();
        let ref_vids: Vec<_> = (0..250)
            .map(|i| json!({ "title": "V", "url": format!("https://video.example.com/r{i}") }))
            .collect();
        let mut too_many_videos = minimal_walkthrough_value();
        too_many_videos["walkthrough"]["nodes"][0]["events"][0]["videos"] = json!(wt_vids);
        too_many_videos["reference_sections"] = json!([{
            "id": "sec_vid",
            "title": "Videos",
            "items": [{ "title": "T", "body": "B", "videos": ref_vids }]
        }]);
        assert_has_error(&validate_value(&too_many_videos), ERR_LIMIT_EXCEEDED);
    }

    #[test]
    fn enforces_dag_rules_and_deadline_ancestry() {
        // Self-loop
        let mut self_loop = minimal_walkthrough_value();
        self_loop["walkthrough"]["edges"] = json!([{ "from": "ch1_start", "to": "ch1_start" }]);
        assert_has_error(&validate_value(&self_loop), ERR_SELF_LOOP);

        // Duplicate edge
        let mut dup_edge = minimal_walkthrough_value();
        dup_edge["walkthrough"]["edges"].as_array_mut().unwrap().push(json!({
            "from": "ch1_start",
            "to": "ch1_gate"
        }));
        assert_has_error(&validate_value(&dup_edge), ERR_DUPLICATE_EDGE);

        // Dangling edge and dangling deadline
        let mut dangling = minimal_walkthrough_value();
        dangling["walkthrough"]["edges"] = json!([{ "from": "ch1_start", "to": "no_such" }]);
        dangling["walkthrough"]["nodes"][0]["events"][0]["deadline_node_id"] = json!("missing_dl");
        let report = validate_value(&dangling);
        assert_has_error(&report, ERR_DANGLING_REFERENCE);
        assert!(report.errors.iter().filter(|e| e.code == ERR_DANGLING_REFERENCE).count() == 2);

        // Cycle detection (n_tail is NOT part of the cycle)
        let cyclic = json!({
            "schema_version": 1,
            "guide_kind": "walkthrough",
            "meta": { "title": "Cyclic" },
            "references": [{ "title": "Ref", "url": "https://example.com" }],
            "walkthrough": {
                "nodes": [
                    { "id": "n_head", "title": "Head" },
                    { "id": "n_a", "title": "A" },
                    { "id": "n_b", "title": "B" },
                    { "id": "n_tail", "title": "Tail" }
                ],
                "edges": [
                    { "from": "n_head", "to": "n_a" },
                    { "from": "n_a", "to": "n_b" },
                    { "from": "n_b", "to": "n_a" },
                    { "from": "n_b", "to": "n_tail" }
                ]
            }
        });
        let report = validate_value(&cyclic);
        assert_has_error(&report, ERR_CYCLE_DETECTED);
        let cycle_msg = &report.errors.iter().find(|e| e.code == ERR_CYCLE_DETECTED).unwrap().message;
        assert!(cycle_msg.contains("n_a") && cycle_msg.contains("n_b"), "{cycle_msg}");
        assert!(!cycle_msg.contains("n_tail") && !cycle_msg.contains("n_head"), "{cycle_msg}");

        // Deadline rules: self, descendant, and parallel branch allowed; strict ancestor rejected.
        let make_deadline_guide = |deadline: &str| {
            json!({
                "schema_version": 1,
                "guide_kind": "walkthrough",
                "meta": { "title": "Deadlines" },
                "references": [{ "title": "Ref", "url": "https://example.com" }],
                "walkthrough": {
                    "nodes": [
                        { "id": "n_root", "title": "Root" },
                        {
                            "id": "n_side",
                            "title": "Side",
                            "events": [{
                                "id": "ev_dl",
                                "title": "Missable",
                                "missable": true,
                                "deadline_node_id": deadline,
                                "action_hint": "Act now"
                            }]
                        },
                        { "id": "n_main_gate", "title": "Gate" },
                        { "id": "n_side_end", "title": "Side End" }
                    ],
                    "edges": [
                        { "from": "n_root", "to": "n_side" },
                        { "from": "n_root", "to": "n_main_gate" },
                        { "from": "n_side", "to": "n_side_end" }
                    ]
                }
            })
        };
        assert!(validate_value(&make_deadline_guide("n_side")).ok); // self
        assert!(validate_value(&make_deadline_guide("n_side_end")).ok); // descendant
        assert!(validate_value(&make_deadline_guide("n_main_gate")).ok); // parallel branch
        assert_has_error(&validate_value(&make_deadline_guide("n_root")), ERR_INVALID_DEADLINE); // strict ancestor
    }

    #[test]
    fn enforces_url_whitelist_for_links_and_images() {
        let valid_img_urls = [
            "https://cdn.example.com/a.png",
            "https://cdn.example.com:8443/path?user=a@b#frag",
            "https://zh.wikipedia.org/wiki/皇家骑士团.png",
            "https://[2001:4860:4860::8888]/img.png",
            "https://1.1.1.1/img.png",
            "https://172.15.255.255/img.png",
            "https://172.32.0.1/img.png",
            "https://100.63.255.255/img.png",
            "https://100.128.0.1/img.png",
            "https://192.167.0.1/img.png",
            "https://cdn.123.example.com/img.png",
        ];
        for url in valid_img_urls {
            assert!(validate_http_url(url, true).is_ok(), "expected allowed image URL: {url}");
        }

        let blocked_img_urls = [
            "http://cdn.example.com/a.png",
            "data:image/png;base64,AAAA",
            "file:///C:/a.png",
            "javascript:alert(1)",
            "https://user:pass@cdn.example.com/a.png",
            "https://cdn.example.com@127.0.0.1/a.png",
            "https://localhost/a.png",
            "https://LOCALHOST./a.png",
            "https://sub.localhost/a.png",
            "https://sub.localhost./a.png",
            "https://127.0.0.1/a.png",
            "https://127.255.0.1:8080/a.png",
            "https://10.0.0.1/a.png",
            "https://172.16.0.1/a.png",
            "https://172.31.255.254/a.png",
            "https://192.168.1.1/a.png",
            "https://169.254.169.254/latest/meta-data",
            "https://0.0.0.0/a.png",
            "https://0.1.2.3/a.png",
            "https://100.64.0.1/a.png",
            "https://100.127.255.255/a.png",
            "https://224.0.0.1/a.png",
            "https://255.255.255.255/a.png",
            "https://240.0.0.1/a.png",
            "https://198.18.0.1/a.png",
            "https://127.1/a.png",
            "https://0x7f000001/a.png",
            "https://2130706433/a.png",
            "https://0177.0.0.1/a.png",
            "https://[::1]/a.png",
            "https://[::]/a.png",
            "https://[fc00::1]/a.png",
            "https://[fd12:3456::1]/a.png",
            "https://[fe80::1]/a.png",
            "https://[ff02::1]/a.png",
            "https://[::ffff:127.0.0.1]/a.png",
            "https://[::ffff:10.0.0.5]/a.png",
            "https://[::ffff:192.168.1.10]/a.png",
            "https://[::127.0.0.1]/a.png",
            "https://cdn.example.com/a b.png",
            "https://cdn.example.com/a\n.png",
            "https://cdn.example.com\\@evil.com/a.png",
            "https://[fe80::1%25eth0]/a.png",
            "https://example.com:0/a.png",
            "https://example.com:99999/a.png",
            "https:///no-host.png",
        ];
        for url in blocked_img_urls {
            assert!(validate_http_url(url, true).is_err(), "expected blocked image URL: {url}");
        }

        // General link rules allow http:// and https:// with query '@', block creds/bad schemes/control chars.
        assert!(validate_http_url("http://example.com/guide", false).is_ok());
        assert!(validate_http_url("https://example.com/guide?a=1@2", false).is_ok());
        assert!(validate_http_url("http://[::1]:8080/guide", false).is_ok());
        assert!(validate_http_url("https://user:pass@example.com/guide", false).is_err());
        assert!(validate_http_url("ftp://example.com/file", false).is_err());
        assert!(validate_http_url("javascript:void(0)", false).is_err());
        assert!(validate_http_url("http://example.com/\r\n", false).is_err());
        assert!(validate_http_url("http://", false).is_err());

        // Wired into validator error reporting.
        let mut v = minimal_walkthrough_value();
        v["walkthrough"]["nodes"][0]["events"][0]["images"] = json!([
            {
                "url": "http://127.0.0.1/local.png",
                "caption": "bad",
                "source_page_url": "javascript:alert(1)"
            }
        ]);
        v["walkthrough"]["nodes"][0]["events"][0]["videos"] = json!([
            { "title": "bad", "url": "data:text/html,hi" }
        ]);
        let report = validate_value(&v);
        assert_eq!(report.errors.iter().filter(|e| e.code == ERR_INVALID_URL).count(), 3);
    }

    #[test]
    fn topological_order_is_deterministic_by_original_index() {
        let wt: Walkthrough = serde_json::from_value(json!({
            "nodes": [
                { "id": "n_0", "title": "0" },
                { "id": "n_1", "title": "1" },
                { "id": "n_2", "title": "2" },
                { "id": "n_3", "title": "3" }
            ],
            "edges": [
                { "from": "n_2", "to": "n_3" },
                { "from": "n_1", "to": "n_3" }
            ]
        }))
        .unwrap();
        // Ready initially: 0, 1, 2 -> pop 0, 1, 2; then 3 becomes ready.
        assert_eq!(topological_order(&wt), Ok(vec![0, 1, 2, 3]));
    }

    #[test]
    fn state_machine_truth_table_complete_node_and_reset() {
        let guide: Guide = serde_json::from_value(json!({
            "schema_version": 1,
            "guide_kind": "walkthrough",
            "meta": { "title": "State" },
            "references": [{ "title": "Ref", "url": "https://example.com" }],
            "walkthrough": {
                "nodes": [
                    {
                        "id": "n_events",
                        "title": "Events",
                        "events": [
                            { "id": "ev_1", "title": "E1", "missable": true, "deadline_node_id": "n_zero", "action_hint": "Do E1" },
                            { "id": "ev_2", "title": "E2" },
                            { "id": "ev_3", "title": "E3" }
                        ]
                    },
                    { "id": "n_zero", "title": "Zero" }
                ],
                "edges": [
                    { "from": "n_events", "to": "n_zero" }
                ]
            }
        }))
        .unwrap();

        let mut progress = GuideProgress::default();
        assert_eq!(project_summary(&guide, &progress), (2, 0));
        assert_eq!(completion_percent(0, 2), 0);

        // Mark ev_1 missed -> node becomes InProgress.
        set_event_status(&guide, &mut progress, "ev_1", EventStatus::Missed).unwrap();
        assert_eq!(
            derive_node_status(&guide.walkthrough.as_ref().unwrap().nodes[0], &progress),
            NodeStatus::InProgress
        );
        assert_eq!(project_summary(&guide, &progress), (2, 0));

        // Setting Pending removes the key.
        set_event_status(&guide, &mut progress, "ev_2", EventStatus::Completed).unwrap();
        assert!(progress.events.contains_key("ev_2"));
        set_event_status(&guide, &mut progress, "ev_2", EventStatus::Pending).unwrap();
        assert!(!progress.events.contains_key("ev_2"));

        // complete_node only transitions Pending -> Completed, preserving Missed.
        complete_node(&guide, &mut progress, "n_events").unwrap();
        assert_eq!(progress.events.get("ev_1"), Some(&EventStatus::Missed));
        assert_eq!(progress.events.get("ev_2"), Some(&EventStatus::Completed));
        assert_eq!(progress.events.get("ev_3"), Some(&EventStatus::Completed));
        assert_eq!(project_summary(&guide, &progress), (2, 1));
        assert_eq!(completion_percent(1, 2), 50);

        // Zero-event node transitions & key omission on NotStarted.
        set_zero_event_node_status(&guide, &mut progress, "n_zero", NodeStatus::InProgress).unwrap();
        assert_eq!(progress.nodes.get("n_zero"), Some(&NodeStatus::InProgress));
        set_zero_event_node_status(&guide, &mut progress, "n_zero", NodeStatus::NotStarted).unwrap();
        assert!(!progress.nodes.contains_key("n_zero"));
        complete_node(&guide, &mut progress, "n_zero").unwrap();
        assert_eq!(project_summary(&guide, &progress), (2, 2));
        assert_eq!(completion_percent(2, 2), 100);

        // Reject zero-event mutation on event-bearing node & missing IDs return StaleGuide.
        assert!(matches!(
            set_zero_event_node_status(&guide, &mut progress, "n_events", NodeStatus::Completed),
            Err(GuideError::InvalidOperation(_))
        ));
        assert!(matches!(
            set_event_status(&guide, &mut progress, "ev_missing", EventStatus::Completed),
            Err(GuideError::StaleGuide(_))
        ));
        assert!(matches!(
            complete_node(&guide, &mut progress, "n_missing"),
            Err(GuideError::StaleGuide(_))
        ));

        // Progress ignores stale progress.nodes entry for event-bearing node.
        progress.nodes.insert("n_events".to_owned(), NodeStatus::NotStarted);
        assert_eq!(
            derive_node_status(&guide.walkthrough.as_ref().unwrap().nodes[0], &progress),
            NodeStatus::Completed
        );

        // Check GuideView missed_count and deadline_reminders (ev_1 is Missed so not in deadline_reminders).
        let view = build_guide_view(&guide, &progress);
        assert_eq!(view.nodes[0].missed_count, 1);
        assert_eq!(view.nodes[0].missable_pending_count, 0);
        assert_eq!(view.nodes[1].deadline_reminders.len(), 0);
        assert_eq!(view.nodes[0].successors, vec!["n_zero".to_owned()]);
        assert_eq!(view.nodes[1].predecessors, vec!["n_events".to_owned()]);

        // If ev_1 goes back to Pending, deadline_reminders on n_zero includes it.
        set_event_status(&guide, &mut progress, "ev_1", EventStatus::Pending).unwrap();
        let view = build_guide_view(&guide, &progress);
        assert_eq!(view.nodes[0].missable_pending_count, 1);
        assert_eq!(view.nodes[1].deadline_reminders.len(), 1);
        assert_eq!(view.nodes[1].deadline_reminders[0].event_id, "ev_1");
        assert_eq!(view.nodes[1].deadline_reminders[0].owner_node_id, "n_events");

        // Reset clears both maps and keeps schema_version = 1.
        reset_progress(&mut progress);
        assert_eq!(progress.schema_version, SCHEMA_VERSION);
        assert!(progress.nodes.is_empty() && progress.events.is_empty());
        assert_eq!(project_summary(&guide, &progress), (2, 0));

        // Reference guide always projects (0, 0).
        let ref_guide: Guide = serde_json::from_value(minimal_reference_value()).unwrap();
        assert_eq!(project_summary(&ref_guide, &progress), (0, 0));
        assert_eq!(completion_percent(0, 0), 0);
    }

    #[test]
    fn reconciliation_preserves_moved_events_and_flags_losses() {
        let old_guide: Guide = serde_json::from_value(json!({
            "schema_version": 1,
            "guide_kind": "walkthrough",
            "meta": { "title": "Old" },
            "references": [{ "title": "Ref", "url": "https://example.com" }],
            "walkthrough": {
                "nodes": [
                    {
                        "id": "n_a",
                        "title": "A",
                        "events": [{ "id": "ev_moved", "title": "Moved" }]
                    },
                    {
                        "id": "n_b",
                        "title": "B",
                        "events": [{ "id": "ev_dropped", "title": "Dropped" }]
                    },
                    {
                        "id": "n_c",
                        "title": "C"
                    }
                ],
                "edges": []
            }
        }))
        .unwrap();

        let mut progress = GuideProgress::default();
        set_event_status(&old_guide, &mut progress, "ev_moved", EventStatus::Completed).unwrap();
        set_event_status(&old_guide, &mut progress, "ev_dropped", EventStatus::Completed).unwrap();
        complete_node(&old_guide, &mut progress, "n_c").unwrap();

        // Safe edit: move ev_moved to n_b, add new event to n_a (drops n_a back to InProgress), keep n_c.
        let safe_new: Guide = serde_json::from_value(json!({
            "schema_version": 1,
            "guide_kind": "walkthrough",
            "meta": { "title": "New Safe" },
            "references": [{ "title": "Ref", "url": "https://example.com" }],
            "walkthrough": {
                "nodes": [
                    {
                        "id": "n_a",
                        "title": "A",
                        "events": [{ "id": "ev_added", "title": "Added" }]
                    },
                    {
                        "id": "n_b",
                        "title": "B",
                        "events": [
                            { "id": "ev_moved", "title": "Moved" },
                            { "id": "ev_dropped", "title": "Dropped" }
                        ]
                    },
                    { "id": "n_c", "title": "C" },
                    { "id": "n_d", "title": "D" }
                ],
                "edges": []
            }
        }))
        .unwrap();

        let safe_rec = reconcile_progress(&old_guide, &progress, &safe_new);
        assert!(!safe_rec.has_progress_loss());
        assert_eq!(safe_rec.matched_nodes, 3);
        assert_eq!(safe_rec.added_nodes, 1);
        assert_eq!(safe_rec.removed_completed_nodes, 0);
        assert_eq!(safe_rec.removed_completed_events, 0);
        assert!(!safe_rec.kind_changed);
        // Moved event stays completed in the new guide; node n_a with newly added pending event becomes NotStarted/InProgress.
        assert_eq!(progress.events.get("ev_moved"), Some(&EventStatus::Completed));
        assert_eq!(
            derive_node_status(&safe_new.walkthrough.as_ref().unwrap().nodes[0], &progress),
            NodeStatus::NotStarted
        );
        assert_eq!(
            derive_node_status(&safe_new.walkthrough.as_ref().unwrap().nodes[1], &progress),
            NodeStatus::Completed
        );

        // Destructive edit: drop completed n_c and ev_dropped, keep ev_moved in n_a.
        let lossy_new: Guide = serde_json::from_value(json!({
            "schema_version": 1,
            "guide_kind": "walkthrough",
            "meta": { "title": "Lossy" },
            "references": [{ "title": "Ref", "url": "https://example.com" }],
            "walkthrough": {
                "nodes": [
                    {
                        "id": "n_a",
                        "title": "A",
                        "events": [{ "id": "ev_moved", "title": "Moved" }]
                    }
                ],
                "edges": []
            }
        }))
        .unwrap();

        let lossy_rec = reconcile_progress(&old_guide, &progress, &lossy_new);
        assert!(lossy_rec.has_progress_loss());
        assert_eq!(lossy_rec.removed_completed_node_ids, vec!["n_b".to_owned(), "n_c".to_owned()]);
        assert_eq!(lossy_rec.removed_completed_event_ids, vec!["ev_dropped".to_owned()]);
        assert_eq!(lossy_rec.removed_completed_nodes, 2);
        assert_eq!(lossy_rec.removed_completed_events, 1);

        // Kind change flags kind_changed.
        let ref_new: Guide = serde_json::from_value(minimal_reference_value()).unwrap();
        let kind_rec = reconcile_progress(&old_guide, &progress, &ref_new);
        assert!(kind_rec.has_progress_loss());
        assert!(kind_rec.kind_changed);
        assert_eq!(kind_rec.removed_completed_nodes, 3);
        assert_eq!(kind_rec.removed_completed_events, 2);
    }

    #[test]
    fn incremental_import_new_event_moves_completed_node_to_in_progress() {
        let mut progress = GuideProgress::default();
        let old_guide: Guide = serde_json::from_value(json!({
            "schema_version": 1,
            "guide_kind": "walkthrough",
            "meta": { "title": "Old" },
            "references": [{ "title": "Ref", "url": "https://example.com" }],
            "walkthrough": {
                "nodes": [{
                    "id": "n_a",
                    "title": "A",
                    "events": [{ "id": "ev_1", "title": "One" }]
                }],
                "edges": []
            }
        }))
        .unwrap();
        complete_node(&old_guide, &mut progress, "n_a").unwrap();
        assert_eq!(project_summary(&old_guide, &progress), (1, 1));

        let new_guide: Guide = serde_json::from_value(json!({
            "schema_version": 1,
            "guide_kind": "walkthrough",
            "meta": { "title": "New" },
            "references": [{ "title": "Ref", "url": "https://example.com" }],
            "walkthrough": {
                "nodes": [{
                    "id": "n_a",
                    "title": "A",
                    "events": [
                        { "id": "ev_1", "title": "One" },
                        { "id": "ev_2", "title": "Two" }
                    ]
                }],
                "edges": []
            }
        }))
        .unwrap();
        let rec = reconcile_progress(&old_guide, &progress, &new_guide);
        assert!(!rec.has_progress_loss());
        assert_eq!(
            derive_node_status(&new_guide.walkthrough.as_ref().unwrap().nodes[0], &progress),
            NodeStatus::InProgress
        );
        assert_eq!(project_summary(&new_guide, &progress), (1, 0));
    }

    #[test]
    fn guide_error_display_and_progress_serde_roundtrip() {
        let mut progress = GuideProgress::default();
        progress.nodes.insert("n_zero".to_owned(), NodeStatus::Completed);
        progress.events.insert("ev_1".to_owned(), EventStatus::Missed);
        let serialized = serde_json::to_string(&progress).unwrap();
        let parsed: GuideProgress = serde_json::from_str(&serialized).unwrap();
        assert_eq!(parsed, progress);

        // Unknown field in progress JSON is rejected.
        assert!(serde_json::from_str::<GuideProgress>(r#"{"schema_version":1,"foo":1}"#).is_err());

        let err = GuideError::ProgressLossBlocked(ProgressReconciliation {
            matched_nodes: 1,
            added_nodes: 0,
            removed_completed_nodes: 2,
            removed_completed_events: 3,
            removed_completed_node_ids: vec!["n_1".to_owned(), "n_2".to_owned()],
            removed_completed_event_ids: vec!["e_1".to_owned(), "e_2".to_owned(), "e_3".to_owned()],
            kind_changed: false,
        });
        assert!(err.to_string().contains("removed_completed_nodes=2"));
    }
}
