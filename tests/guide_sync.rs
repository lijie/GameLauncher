#![cfg(windows)]

use anyhow::Result;
use game_launcher::guide::{
    ERR_DANGLING_REFERENCE, ERR_FILE_TOO_LARGE, EventStatus, GuideImportMode, GuideKind,
    MAX_FILE_BYTES, NodeStatus,
};
use game_launcher::{
    GuideChange, GuideSync, Installation, Library, associate_game, sync_drive,
};
use rusqlite::{Connection, params};
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use tempfile::{TempDir, tempdir};

const CLI: &str = env!("CARGO_BIN_EXE_game-launcher");
const GUIDES_DIR: &str = "game-launcher-guides-v1";
const PROGRESS_DIR: &str = "game-launcher-guide-progress-v1";

struct Device {
    data: TempDir,
    drive_root: PathBuf,
    shared: PathBuf,
    library: Library,
}

impl Device {
    fn new(root: &Path, name: &str) -> Result<Self> {
        let data = tempfile::tempdir_in(root)?;
        let drive_root = root.join(name).join("drive");
        let shared = drive_root.join("GameLauncher");
        fs::create_dir_all(&shared)?;
        let library = Library::open(data.path())?;
        Ok(Self {
            data,
            drive_root,
            shared,
            library,
        })
    }

    fn sync(&mut self) -> Result<GuideSync> {
        self.library.sync_entries(&self.shared)?;
        self.library.sync_guides(&self.shared)
    }

    fn entry_id(&self, game_id: i64) -> Result<String> {
        self.library.shared_entry_id(game_id)
    }
}

fn add_game(library: &mut Library, title: &str) -> Result<i64> {
    let exe = std::env::current_exe()?;
    Ok(library
        .add(
            title.to_owned(),
            Installation {
                executable: exe,
                args: vec!["--flag".to_owned()],
                working_directory: None,
                save_directory: None,
            },
            None,
        )?
        .id)
}

fn walkthrough_v1() -> Value {
    json!({
        "schema_version": 1,
        "guide_kind": "walkthrough",
        "meta": {
            "title": "Test Walkthrough v1",
            "game_version": "1.0",
            "language": "zh-CN",
            "spoiler_policy": "no_story_spoilers",
            "summary": "Initial guide."
        },
        "references": [
            { "title": "Wiki", "url": "https://example.com/wiki" }
        ],
        "walkthrough": {
            "nodes": [
                {
                    "id": "ch1_start",
                    "chapter": "Chapter 1",
                    "branch": "main",
                    "title": "Opening Town",
                    "summary": "First area.",
                    "events": [
                        {
                            "id": "evt_a",
                            "title": "Talk to NPC",
                            "missable": true,
                            "action_hint": "Speak before leaving town."
                        }
                    ]
                },
                {
                    "id": "ch1_gate",
                    "chapter": "Chapter 1",
                    "branch": "main",
                    "title": "Castle Gate",
                    "summary": "Second area.",
                    "events": [
                        {
                            "id": "evt_b",
                            "title": "Defeat Guard"
                        }
                    ]
                }
            ],
            "edges": [
                { "from": "ch1_start", "to": "ch1_gate", "label": "next" }
            ]
        }
    })
}

fn walkthrough_v1_expanded() -> Value {
    json!({
        "schema_version": 1,
        "guide_kind": "walkthrough",
        "meta": {
            "title": "Test Walkthrough v2 (Expanded)",
            "game_version": "1.1",
            "language": "zh-CN",
            "spoiler_policy": "no_story_spoilers",
            "summary": "Updated summary preserving existing IDs."
        },
        "references": [
            { "title": "Wiki", "url": "https://example.com/wiki" }
        ],
        "walkthrough": {
            "nodes": [
                {
                    "id": "ch1_start",
                    "chapter": "Chapter 1",
                    "branch": "main",
                    "title": "Opening Town (Revised)",
                    "summary": "Updated first area.",
                    "events": [
                        {
                            "id": "evt_a",
                            "title": "Talk to NPC",
                            "missable": true,
                            "action_hint": "Speak before leaving town."
                        }
                    ]
                },
                {
                    "id": "ch1_gate",
                    "chapter": "Chapter 1",
                    "branch": "main",
                    "title": "Castle Gate",
                    "summary": "Second area.",
                    "events": [
                        {
                            "id": "evt_b",
                            "title": "Defeat Guard"
                        }
                    ]
                },
                {
                    "id": "ch2_shrine",
                    "chapter": "Chapter 2",
                    "branch": "main",
                    "title": "Earth Shrine",
                    "summary": "Third area.",
                    "events": [
                        {
                            "id": "evt_c",
                            "title": "Collect Relic"
                        }
                    ]
                }
            ],
            "edges": [
                { "from": "ch1_start", "to": "ch1_gate", "label": "next" },
                { "from": "ch1_gate", "to": "ch2_shrine", "label": "next" }
            ]
        }
    })
}

fn walkthrough_removed_first_node() -> Value {
    json!({
        "schema_version": 1,
        "guide_kind": "walkthrough",
        "meta": {
            "title": "Restructured Guide",
            "language": "zh-CN"
        },
        "references": [
            { "title": "Wiki", "url": "https://example.com/wiki" }
        ],
        "walkthrough": {
            "nodes": [
                {
                    "id": "ch1_gate",
                    "title": "Castle Gate",
                    "events": [
                        { "id": "evt_b", "title": "Defeat Guard" }
                    ]
                }
            ],
            "edges": []
        }
    })
}

fn reference_guide(title: &str) -> Value {
    json!({
        "schema_version": 1,
        "guide_kind": "reference",
        "meta": { "title": title },
        "references": [
            { "title": "Frame Data", "url": "https://example.com/frames" }
        ],
        "reference_sections": [
            {
                "id": "sec_basics",
                "title": "Basics",
                "items": [
                    { "title": "Anti-air", "body": "Use crouching heavy punch." }
                ]
            }
        ]
    })
}

fn json_bytes(v: &Value) -> Vec<u8> {
    serde_json::to_vec(v).unwrap()
}

fn invoke_cli(data: &Path, args: &[&str]) -> Output {
    Command::new(CLI)
        .env("GAME_LAUNCHER_DATA_DIR", data)
        .args(args)
        .output()
        .unwrap()
}

fn list_files(root: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    if !root.is_dir() {
        return found;
    }
    let mut stack = vec![root.to_owned()];
    while let Some(dir) = stack.pop() {
        for entry in fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                stack.push(path);
            } else {
                found.push(path.strip_prefix(root).unwrap().to_owned());
            }
        }
    }
    found.sort();
    found
}

fn transport_matching(from: &Path, to: &Path, pred: impl Fn(&str) -> bool) -> usize {
    let mut copied = 0;
    for rel in list_files(from) {
        let key = rel.to_string_lossy().replace('\\', "/");
        if pred(&key) {
            let dst = to.join(&rel);
            fs::create_dir_all(dst.parent().unwrap()).unwrap();
            if !dst.exists() {
                fs::copy(from.join(&rel), dst).unwrap();
                copied += 1;
            }
        }
    }
    copied
}

fn transport_all(from: &Path, to: &Path) -> usize {
    transport_matching(from, to, |_| true)
}

fn parse_rev_number(filename: &str, entry_id: &str) -> Option<i64> {
    let rest = filename.strip_prefix(entry_id)?.strip_prefix('.')?;
    let (rev_str, _) = rest.split_once('.')?;
    rev_str.parse().ok()
}

fn max_stream_rev(dir: &Path, entry_id: &str) -> Option<i64> {
    if !dir.is_dir() {
        return None;
    }
    fs::read_dir(dir)
        .unwrap()
        .filter_map(|e| e.ok())
        .filter_map(|e| {
            let name = e.file_name();
            parse_rev_number(name.to_str()?, entry_id)
        })
        .max()
}

fn open_db(data: &Path) -> Connection {
    Connection::open(data.join("library.sqlite3")).unwrap()
}

fn user_version(conn: &Connection) -> u32 {
    conn.pragma_query_value(None, "user_version", |r| r.get(0))
        .unwrap()
}

fn find_game_overview(
    library: &Library,
    game_id: i64,
    archived: bool,
) -> game_launcher::GameOverview {
    library
        .browse_overview(archived)
        .unwrap()
        .into_iter()
        .find(|g| g.game.id == game_id)
        .expect("game should be present in browse_overview")
}

// ---------------------------------------------------------------------------
// 1. SQLite v19 -> v20 upgrade
// ---------------------------------------------------------------------------

#[test]
fn upgrade_from_v19_to_v20_preserves_games_installations_and_sessions() -> Result<()> {
    let dir = tempdir()?;
    let data = dir.path().join("data");
    let mut library = Library::open(&data)?;
    let game_id = add_game(&mut library, "Legacy RPG")?;
    drop(library);

    let conn = open_db(&data);
    // Library::open upgrades the schema to the latest version (v21+).
    assert_eq!(user_version(&conn), 21);
    conn.execute(
        "INSERT INTO play_sessions
            (game_id, game_pid, worker_pid, started_unix_ms, ended_unix_ms, duration_ms, exit_code, interrupted, session_id, sort_rank)
         VALUES (?1, 100, 101, 1000, 5000, 4000, 0, 0, '0123456789abcdef0123456789abcdef', 1.0)",
        params![game_id],
    )?;
    // Roll back strictly to the real v19 schema state (without guide tables).
    conn.execute_batch(
        "DROP TABLE guide_payloads;
         DROP TABLE guide_summaries;
         PRAGMA user_version = 19;",
    )?;
    assert_eq!(user_version(&conn), 19);
    drop(conn);

    // Re-open triggers v19 -> v20 (and subsequent v21) migration.
    let library = Library::open(&data)?;
    let conn = open_db(&data);
    assert_eq!(user_version(&conn), 21);
    for table in ["guide_summaries", "guide_payloads"] {
        let exists: bool = conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM sqlite_schema WHERE type = 'table' AND name = ?1)",
            [table],
            |r| r.get(0),
        )?;
        assert!(exists, "missing table {table} after migration");
    }

    let overview = find_game_overview(&library, game_id, false);
    assert_eq!(overview.game.title, "Legacy RPG");
    assert!(overview.game.installed);
    assert_eq!(overview.guide_kind, None);
    assert_eq!(overview.guide_total_nodes, None);
    assert_eq!(overview.guide_completed_nodes, None);

    let details = library.game_details(game_id)?;
    assert_eq!(details.installation.args, vec!["--flag"]);

    let sessions = library.sessions(game_id)?;
    assert_eq!(sessions.len(), 1);
    let stats = library.play_stats(game_id)?;
    assert_eq!(stats.total_played_ms, 4000);
    Ok(())
}

// ---------------------------------------------------------------------------
// 2. browse_overview 4 states
// ---------------------------------------------------------------------------

#[test]
fn browse_overview_reports_four_guide_states() -> Result<()> {
    let dir = tempdir()?;
    let mut library = Library::open(dir.path())?;
    let game_id = add_game(&mut library, "Four States Game")?;

    // State 1: no guide
    let o = find_game_overview(&library, game_id, false);
    assert_eq!(o.guide_kind, None);
    assert_eq!(o.guide_total_nodes, None);
    assert_eq!(o.guide_completed_nodes, None);

    // State 2: walkthrough
    library.import_guide(game_id, &json_bytes(&walkthrough_v1()), GuideImportMode::Safe, false)?;
    library.guide_change(
        game_id,
        GuideChange::SetEvent {
            event_id: "evt_a".to_owned(),
            status: EventStatus::Completed,
        },
    )?;
    let o = find_game_overview(&library, game_id, false);
    assert_eq!(o.guide_kind.as_deref(), Some("walkthrough"));
    assert_eq!(o.guide_total_nodes, Some(2));
    assert_eq!(o.guide_completed_nodes, Some(1));

    // State 3: reference (total/completed must be None)
    library.import_guide(
        game_id,
        &json_bytes(&reference_guide("Fighter Tech")),
        GuideImportMode::ResetProgress,
        false,
    )?;
    let o = find_game_overview(&library, game_id, false);
    assert_eq!(o.guide_kind.as_deref(), Some("reference"));
    assert_eq!(o.guide_total_nodes, None);
    assert_eq!(o.guide_completed_nodes, None);

    // State 4: deleted = 1 (hidden as no guide)
    library.guide_change(game_id, GuideChange::Delete)?;
    let o = find_game_overview(&library, game_id, false);
    assert_eq!(o.guide_kind, None);
    assert_eq!(o.guide_total_nodes, None);
    assert_eq!(o.guide_completed_nodes, None);
    assert!(library.read_guide_view(game_id)?.is_none());
    Ok(())
}

// ---------------------------------------------------------------------------
// 3. Dual-stream Google Drive sync
// ---------------------------------------------------------------------------

#[test]
fn dual_stream_sync_preserves_guide_update_and_offline_progress() -> Result<()> {
    let root = tempdir()?;
    let mut a = Device::new(root.path(), "a")?;
    let mut b = Device::new(root.path(), "b")?;

    let a_game = add_game(&mut a.library, "Tactics Ogre")?;
    a.library.import_guide(
        a_game,
        &json_bytes(&walkthrough_v1()),
        GuideImportMode::Safe,
        false,
    )?;
    let first_push = a.sync()?;
    assert_eq!(first_push.published_guides, 1);
    assert_eq!(first_push.published_progress, 0);

    transport_all(&a.shared, &b.shared);
    let b_pull = b.sync()?;
    assert_eq!(b_pull.received_guides, 1);
    let b_game = b.library.games()?[0].id;
    assert_eq!(b.library.read_guide_view(b_game)?.unwrap().total_nodes, 2);

    // Offline divergence: A edits/expands guide while B advances progress.
    a.library.import_guide(
        a_game,
        &json_bytes(&walkthrough_v1_expanded()),
        GuideImportMode::Safe,
        false,
    )?;
    b.library.guide_change(
        b_game,
        GuideChange::SetEvent {
            event_id: "evt_a".to_owned(),
            status: EventStatus::Completed,
        },
    )?;

    let a_push = a.sync()?;
    assert_eq!(a_push.published_guides, 1);
    assert_eq!(a_push.published_progress, 0);
    let b_push = b.sync()?;
    assert_eq!(b_push.published_guides, 0);
    assert_eq!(b_push.published_progress, 1);

    transport_all(&a.shared, &b.shared);
    transport_all(&b.shared, &a.shared);

    let a_final = a.sync()?;
    let b_final = b.sync()?;
    assert_eq!(a_final.received_progress, 1);
    assert_eq!(b_final.received_guides, 1);

    for (dev, gid) in [(&a, a_game), (&b, b_game)] {
        let view = dev.library.read_guide_view(gid)?.unwrap();
        assert_eq!(view.meta.title, "Test Walkthrough v2 (Expanded)");
        assert_eq!(view.total_nodes, 3);
        assert_eq!(view.completed_nodes, 1);
        let start = view.nodes.iter().find(|n| n.id == "ch1_start").unwrap();
        assert_eq!(start.status, NodeStatus::Completed);
        assert_eq!(start.events[0].status, EventStatus::Completed);
        let overview = find_game_overview(&dev.library, gid, false);
        assert_eq!(overview.guide_total_nodes, Some(3));
        assert_eq!(overview.guide_completed_nodes, Some(1));
    }
    Ok(())
}

#[test]
fn corrupt_higher_revision_is_skipped_falls_back_and_is_overtaken() -> Result<()> {
    let root = tempdir()?;
    let mut a = Device::new(root.path(), "a")?;
    let mut b = Device::new(root.path(), "b")?;

    let a_game = add_game(&mut a.library, "Corrupt Sync Game")?;
    let entry_id = a.entry_id(a_game)?;
    a.library.import_guide(
        a_game,
        &json_bytes(&walkthrough_v1()),
        GuideImportMode::Safe,
        false,
    )?;
    a.library.guide_change(
        a_game,
        GuideChange::SetEvent {
            event_id: "evt_a".to_owned(),
            status: EventStatus::Completed,
        },
    )?;
    a.sync()?;
    transport_all(&a.shared, &b.shared);

    // Plant corrupt higher-rev files in both streams on B's Drive folder.
    let secret = "SECRET_GUIDE_BODY_MUST_NOT_LEAK";
    let bad_guide_path = b
        .shared
        .join(GUIDES_DIR)
        .join(format!("{entry_id}.5.11111111111111111111111111111111.json"));
    fs::write(&bad_guide_path, format!("{{\"partial\":\"{secret}"))?;

    let bad_prog_path = b
        .shared
        .join(PROGRESS_DIR)
        .join(format!("{entry_id}.9.22222222222222222222222222222222.json"));
    fs::write(&bad_prog_path, format!("{{\"partial\":\"{secret}"))?;

    let b_sync = b.sync()?;
    assert_eq!(b_sync.skipped_corrupt, 2);
    assert_eq!(b_sync.received_guides, 1);
    assert_eq!(b_sync.received_progress, 1);
    assert!(!b_sync.warnings.is_empty());
    let b_drive_text = b.shared.to_string_lossy();
    for w in &b_sync.warnings {
        assert!(!w.contains(secret), "warning leaked body: {w}");
        assert!(
            !w.contains(b_drive_text.as_ref()),
            "warning leaked full path: {w}"
        );
    }

    // B fell back cleanly to valid rev 1 for both streams.
    let b_game = b.library.games()?[0].id;
    let view = b.library.read_guide_view(b_game)?.unwrap();
    assert_eq!(view.meta.title, "Test Walkthrough v1");
    assert_eq!(view.completed_nodes, 1);

    // Next local publishes on B must jump to max_seen_rev + 1 (6 for guide, 10 for progress).
    b.library.import_guide(
        b_game,
        &json_bytes(&walkthrough_v1_expanded()),
        GuideImportMode::Safe,
        false,
    )?;
    b.library.guide_change(
        b_game,
        GuideChange::SetEvent {
            event_id: "evt_b".to_owned(),
            status: EventStatus::Completed,
        },
    )?;
    let b_push = b.sync()?;
    assert_eq!(b_push.published_guides, 1);
    assert_eq!(b_push.published_progress, 1);
    assert_eq!(max_stream_rev(&b.shared.join(GUIDES_DIR), &entry_id), Some(6));
    assert_eq!(
        max_stream_rev(&b.shared.join(PROGRESS_DIR), &entry_id),
        Some(10)
    );

    // Transport everything (including corrupt files) to A; A picks rev 6 and rev 10 cleanly.
    transport_all(&b.shared, &a.shared);
    let a_pull = a.sync()?;
    assert_eq!(a_pull.skipped_corrupt, 0);
    assert_eq!(a_pull.received_guides, 1);
    assert_eq!(a_pull.received_progress, 1);
    let a_view = a.library.read_guide_view(a_game)?.unwrap();
    assert_eq!(a_view.meta.title, "Test Walkthrough v2 (Expanded)");
    assert_eq!(a_view.completed_nodes, 2);
    Ok(())
}

#[test]
fn delete_tombstone_prevents_old_revision_resurrection() -> Result<()> {
    let root = tempdir()?;
    let mut a = Device::new(root.path(), "a")?;
    let mut b = Device::new(root.path(), "b")?;

    let a_game = add_game(&mut a.library, "Tombstone Game")?;
    a.library.import_guide(
        a_game,
        &json_bytes(&walkthrough_v1()),
        GuideImportMode::Safe,
        false,
    )?;
    a.sync()?;
    transport_all(&a.shared, &b.shared);
    b.sync()?;
    let b_game = b.library.games()?[0].id;
    assert!(b.library.read_guide_view(b_game)?.is_some());

    // A deletes guide (rev 2 tombstone).
    a.library.guide_change(a_game, GuideChange::Delete)?;
    a.sync()?;

    // Even with rev 1 still sitting in both Drive directories, B accepts tombstone and stays deleted.
    transport_all(&a.shared, &b.shared);
    transport_all(&b.shared, &a.shared);
    let b_pull = b.sync()?;
    assert_eq!(b_pull.received_guides, 1);
    assert!(b.library.read_guide_view(b_game)?.is_none());
    assert_eq!(find_game_overview(&b.library, b_game, false).guide_kind, None);

    // Subsequent sync on both devices does not resurrect rev 1.
    a.sync()?;
    b.sync()?;
    assert!(a.library.read_guide_view(a_game)?.is_none());
    assert!(b.library.read_guide_view(b_game)?.is_none());
    Ok(())
}

#[test]
fn reset_progress_and_delete_reimport_suppress_stale_lower_epoch_progress() -> Result<()> {
    // Subcase A: ResetProgress
    {
        let root = tempdir()?;
        let mut a = Device::new(root.path(), "a")?;
        let mut b = Device::new(root.path(), "b")?;

        let a_game = add_game(&mut a.library, "Epoch Reset Game")?;
        let entry_id = a.entry_id(a_game)?;
        a.library.import_guide(
            a_game,
            &json_bytes(&walkthrough_v1()),
            GuideImportMode::Safe,
            false,
        )?;
        a.library.guide_change(
            a_game,
            GuideChange::SetEvent {
                event_id: "evt_a".to_owned(),
                status: EventStatus::Completed,
            },
        )?;
        a.sync()?;
        transport_all(&a.shared, &b.shared);
        b.sync()?;
        let b_game = b.library.games()?[0].id;

        // A resets progress: epoch 1, rev 2.
        a.library.guide_change(a_game, GuideChange::ResetProgress)?;
        a.sync()?;

        // B stays offline in epoch 0 and advances twice to rev 3 (> A's rev 2).
        b.library.guide_change(
            b_game,
            GuideChange::SetEvent {
                event_id: "evt_b".to_owned(),
                status: EventStatus::Completed,
            },
        )?;
        b.library.guide_change(
            b_game,
            GuideChange::SetEvent {
                event_id: "evt_a".to_owned(),
                status: EventStatus::Missed,
            },
        )?;
        b.sync()?;
        assert_eq!(max_stream_rev(&b.shared.join(PROGRESS_DIR), &entry_id), Some(3));

        transport_all(&b.shared, &a.shared);
        transport_all(&a.shared, &b.shared);

        // A sees stale epoch-0 rev 3, keeps epoch 1 empty progress, bumps & republishes rev 4.
        let a_sync = a.sync()?;
        assert_eq!(a_sync.received_progress, 0);
        assert_eq!(a_sync.published_progress, 1);
        assert_eq!(a.library.read_guide_view(a_game)?.unwrap().completed_nodes, 0);
        assert_eq!(max_stream_rev(&a.shared.join(PROGRESS_DIR), &entry_id), Some(4));

        // B pulls A's rev 4 (epoch 1) and adopts empty progress.
        transport_all(&a.shared, &b.shared);
        let b_sync = b.sync()?;
        assert_eq!(b_sync.received_progress, 1);
        assert_eq!(b.library.read_guide_view(b_game)?.unwrap().completed_nodes, 0);
    }

    // Subcase B: delete + re-import
    {
        let root = tempdir()?;
        let mut a = Device::new(root.path(), "a")?;
        let mut b = Device::new(root.path(), "b")?;

        let a_game = add_game(&mut a.library, "Epoch Reimport Game")?;
        a.library.import_guide(
            a_game,
            &json_bytes(&walkthrough_v1()),
            GuideImportMode::Safe,
            false,
        )?;
        a.library.guide_change(
            a_game,
            GuideChange::SetEvent {
                event_id: "evt_a".to_owned(),
                status: EventStatus::Completed,
            },
        )?;
        a.sync()?;
        transport_all(&a.shared, &b.shared);
        b.sync()?;
        let b_game = b.library.games()?[0].id;

        // A deletes then re-imports (epoch 1, progress rev 2).
        a.library.guide_change(a_game, GuideChange::Delete)?;
        a.library.import_guide(
            a_game,
            &json_bytes(&walkthrough_v1()),
            GuideImportMode::Safe,
            false,
        )?;
        a.sync()?;

        // B stays offline on epoch 0 and advances twice to rev 3.
        b.library.guide_change(
            b_game,
            GuideChange::SetEvent {
                event_id: "evt_b".to_owned(),
                status: EventStatus::Completed,
            },
        )?;
        b.library.guide_change(
            b_game,
            GuideChange::SetEvent {
                event_id: "evt_b".to_owned(),
                status: EventStatus::Pending,
            },
        )?;
        b.sync()?;

        transport_all(&b.shared, &a.shared);
        transport_all(&a.shared, &b.shared);

        let a_sync = a.sync()?;
        assert_eq!(a_sync.received_progress, 0);
        assert_eq!(a_sync.published_progress, 1);
        assert_eq!(a.library.read_guide_view(a_game)?.unwrap().completed_nodes, 0);

        transport_all(&a.shared, &b.shared);
        let b_sync = b.sync()?;
        assert_eq!(b_sync.received_progress, 1);
        assert_eq!(b.library.read_guide_view(b_game)?.unwrap().completed_nodes, 0);
    }
    Ok(())
}

#[test]
fn progress_before_guide_stays_hidden_until_guide_arrives() -> Result<()> {
    let root = tempdir()?;
    let mut a = Device::new(root.path(), "a")?;
    let mut b = Device::new(root.path(), "b")?;

    let a_game = add_game(&mut a.library, "Out of Order Game")?;
    a.library.import_guide(
        a_game,
        &json_bytes(&walkthrough_v1()),
        GuideImportMode::Safe,
        false,
    )?;
    a.library.guide_change(
        a_game,
        GuideChange::SetEvent {
            event_id: "evt_a".to_owned(),
            status: EventStatus::Completed,
        },
    )?;
    a.sync()?;

    // Deliver entries + progress stream only (withhold guides stream).
    transport_matching(&a.shared, &b.shared, |p| !p.starts_with(GUIDES_DIR));
    let b_first = b.sync()?;
    assert_eq!(b_first.received_guides, 0);
    assert_eq!(b_first.received_progress, 1);

    let b_game = b.library.games()?[0].id;
    let o = find_game_overview(&b.library, b_game, false);
    assert_eq!(o.guide_kind, None);
    assert_eq!(o.guide_total_nodes, None);
    assert_eq!(o.guide_completed_nodes, None);
    assert!(b.library.read_guide_view(b_game)?.is_none());

    // Now deliver the guide stream and confirm projection catches up immediately.
    transport_matching(&a.shared, &b.shared, |p| p.starts_with(GUIDES_DIR));
    let b_second = b.sync()?;
    assert_eq!(b_second.received_guides, 1);

    let o = find_game_overview(&b.library, b_game, false);
    assert_eq!(o.guide_kind.as_deref(), Some("walkthrough"));
    assert_eq!(o.guide_total_nodes, Some(2));
    assert_eq!(o.guide_completed_nodes, Some(1));
    let view = b.library.read_guide_view(b_game)?.unwrap();
    assert_eq!(view.completed_nodes, 1);
    Ok(())
}

#[test]
fn unknown_entry_id_skipped_and_source_id_resolves_to_canonical_target() -> Result<()> {
    let root = tempdir()?;
    let mut a = Device::new(root.path(), "a")?;
    let source = add_game(&mut a.library, "Source Entry")?;
    let target = add_game(&mut a.library, "Target Entry")?;
    let source_entry_id = a.entry_id(source)?;
    a.sync()?;

    // Re-open around associate_game to avoid lock contention.
    drop(a.library);
    associate_game(a.data.path(), source, target, Some(game_launcher::InstallationChoice::Target))?;
    a.library = Library::open(a.data.path())?;

    fs::create_dir_all(a.shared.join(GUIDES_DIR))?;
    fs::create_dir_all(a.shared.join(PROGRESS_DIR))?;

    // Plant valid envelopes for an unknown entry ID.
    let unknown_id = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
    let guide_env = json!({
        "schema_version": 1,
        "deleted": false,
        "guide": walkthrough_v1()
    });
    let prog_env = json!({
        "schema_version": 1,
        "reset_epoch": 0,
        "progress": {
            "schema_version": 1,
            "nodes": {},
            "events": { "evt_a": "completed" }
        }
    });
    fs::write(
        a.shared
            .join(GUIDES_DIR)
            .join(format!("{unknown_id}.1.bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb.json")),
        serde_json::to_vec(&guide_env)?,
    )?;
    fs::write(
        a.shared
            .join(PROGRESS_DIR)
            .join(format!("{unknown_id}.1.cccccccccccccccccccccccccccccccc.json")),
        serde_json::to_vec(&prog_env)?,
    )?;

    let unknown_sync = a.sync()?;
    assert_eq!(unknown_sync.received_guides, 0);
    assert_eq!(unknown_sync.received_progress, 0);
    assert_eq!(unknown_sync.skipped_corrupt, 0);
    assert!(unknown_sync.warnings.is_empty());

    // Now plant valid envelopes named with the merged source_entry_id.
    fs::write(
        a.shared
            .join(GUIDES_DIR)
            .join(format!("{source_entry_id}.2.dddddddddddddddddddddddddddddddd.json")),
        serde_json::to_vec(&guide_env)?,
    )?;
    fs::write(
        a.shared
            .join(PROGRESS_DIR)
            .join(format!("{source_entry_id}.2.eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee.json")),
        serde_json::to_vec(&prog_env)?,
    )?;

    let alias_sync = a.sync()?;
    assert_eq!(alias_sync.received_guides, 1);
    assert_eq!(alias_sync.received_progress, 1);
    let view = a.library.read_guide_view(target)?.unwrap();
    assert_eq!(view.meta.title, "Test Walkthrough v1");
    assert_eq!(view.completed_nodes, 1);
    Ok(())
}

// ---------------------------------------------------------------------------
// 4. associate_entries migration
// ---------------------------------------------------------------------------

#[test]
fn associate_migrates_source_guide_when_target_empty_without_cloud_tombstone() -> Result<()> {
    let root = tempdir()?;
    let mut dev = Device::new(root.path(), "dev")?;
    let source = add_game(&mut dev.library, "Src")?;
    let target = add_game(&mut dev.library, "Tgt")?;
    let src_eid = dev.entry_id(source)?;
    let tgt_eid = dev.entry_id(target)?;

    dev.library.import_guide(
        source,
        &json_bytes(&walkthrough_v1()),
        GuideImportMode::Safe,
        false,
    )?;
    dev.library.guide_change(
        source,
        GuideChange::SetEvent {
            event_id: "evt_a".to_owned(),
            status: EventStatus::Completed,
        },
    )?;
    drop(dev.library);

    associate_game(
        dev.data.path(),
        source,
        target,
        Some(game_launcher::InstallationChoice::Target),
    )?;
    dev.library = Library::open(dev.data.path())?;

    let view = dev.library.read_guide_view(target)?.unwrap();
    assert_eq!(view.meta.title, "Test Walkthrough v1");
    assert_eq!(view.completed_nodes, 1);

    let conn = open_db(dev.data.path());
    let src_count: i64 = conn.query_row(
        "SELECT COUNT(*) FROM guide_summaries WHERE entry_id = ?1",
        [&src_eid],
        |r| r.get(0),
    )?;
    assert_eq!(src_count, 0);

    // Configure drive and sync: target is published, NO tombstone is published for source.
    dev.library.configure_drive(Some(dev.drive_root.clone()))?;
    drop(dev.library);
    let drive_sync = sync_drive(dev.data.path())?;
    let guides_sync = drive_sync.guides.expect("guides sync report should exist");
    assert_eq!(guides_sync.published_guides, 1);
    assert_eq!(guides_sync.published_progress, 1);

    let files = list_files(&dev.shared.join(GUIDES_DIR));
    assert!(
        files.iter().all(|p| !p.to_string_lossy().starts_with(&src_eid)),
        "source tombstone must not be published: {files:?}"
    );
    assert!(
        files.iter().any(|p| p.to_string_lossy().starts_with(&tgt_eid)),
        "target guide should be published: {files:?}"
    );
    Ok(())
}

#[test]
fn associate_overwrites_target_tombstone_with_bumped_rev_and_epoch() -> Result<()> {
    let root = tempdir()?;
    let mut dev = Device::new(root.path(), "dev")?;
    let source = add_game(&mut dev.library, "Src Active")?;
    let target = add_game(&mut dev.library, "Tgt Deleted")?;
    let src_eid = dev.entry_id(source)?;
    let tgt_eid = dev.entry_id(target)?;

    // Push target to guide_rev = 6 (deleted = 1).
    for _ in 0..5 {
        dev.library.import_guide(
            target,
            &json_bytes(&walkthrough_v1()),
            GuideImportMode::Safe,
            false,
        )?;
    }
    dev.library.guide_change(target, GuideChange::Delete)?;
    dev.sync()?;
    assert_eq!(max_stream_rev(&dev.shared.join(GUIDES_DIR), &tgt_eid), Some(6));

    // Give source guide_rev = 1, progress_rev = 2, reset_epoch = 0.
    dev.library.import_guide(
        source,
        &json_bytes(&walkthrough_v1_expanded()),
        GuideImportMode::Safe,
        false,
    )?;
    dev.library.guide_change(
        source,
        GuideChange::SetEvent {
            event_id: "evt_a".to_owned(),
            status: EventStatus::Completed,
        },
    )?;
    dev.library.guide_change(
        source,
        GuideChange::SetEvent {
            event_id: "evt_b".to_owned(),
            status: EventStatus::Completed,
        },
    )?;
    drop(dev.library);

    associate_game(
        dev.data.path(),
        source,
        target,
        Some(game_launcher::InstallationChoice::Target),
    )?;
    dev.library = Library::open(dev.data.path())?;

    let conn = open_db(dev.data.path());
    let (guide_rev, progress_rev, reset_epoch, deleted): (i64, i64, u64, i32) = conn.query_row(
        "SELECT guide_rev, progress_rev, reset_epoch, deleted FROM guide_summaries WHERE entry_id = ?1",
        [&tgt_eid],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
    )?;
    assert_eq!(deleted, 0);
    assert_eq!(guide_rev, 7);
    assert_eq!(progress_rev, 3);
    assert_eq!(reset_epoch, 1);

    let src_count: i64 = conn.query_row(
        "SELECT COUNT(*) FROM guide_summaries WHERE entry_id = ?1",
        [&src_eid],
        |r| r.get(0),
    )?;
    assert_eq!(src_count, 0);

    let view = dev.library.read_guide_view(target)?.unwrap();
    assert_eq!(view.meta.title, "Test Walkthrough v2 (Expanded)");
    assert_eq!(view.completed_nodes, 2);

    // Syncing publishes rev 7 overriding target's old tombstone rev 6.
    dev.sync()?;
    assert_eq!(max_stream_rev(&dev.shared.join(GUIDES_DIR), &tgt_eid), Some(7));
    Ok(())
}

#[test]
fn associate_keeps_target_guide_when_both_active_and_removes_source_locally() -> Result<()> {
    let root = tempdir()?;
    let mut dev = Device::new(root.path(), "dev")?;
    let source = add_game(&mut dev.library, "Src Guide")?;
    let target = add_game(&mut dev.library, "Tgt Guide")?;
    let src_eid = dev.entry_id(source)?;

    dev.library.import_guide(
        source,
        &json_bytes(&reference_guide("Source Guide")),
        GuideImportMode::Safe,
        false,
    )?;
    dev.library.import_guide(
        target,
        &json_bytes(&reference_guide("Target Guide")),
        GuideImportMode::Safe,
        false,
    )?;
    drop(dev.library);

    associate_game(
        dev.data.path(),
        source,
        target,
        Some(game_launcher::InstallationChoice::Target),
    )?;
    dev.library = Library::open(dev.data.path())?;

    let view = dev.library.read_guide_view(target)?.unwrap();
    assert_eq!(view.meta.title, "Target Guide");
    let conn = open_db(dev.data.path());
    let src_count: i64 = conn.query_row(
        "SELECT COUNT(*) FROM guide_summaries WHERE entry_id = ?1",
        [&src_eid],
        |r| r.get(0),
    )?;
    assert_eq!(src_count, 0);

    dev.sync()?;
    let files = list_files(&dev.shared.join(GUIDES_DIR));
    assert!(
        files.iter().all(|p| !p.to_string_lossy().starts_with(&src_eid)),
        "source tombstone must not be published: {files:?}"
    );
    Ok(())
}

// ---------------------------------------------------------------------------
// 5. Archiving & merged source_id rules
// ---------------------------------------------------------------------------

#[test]
fn archiving_retains_guide_and_cli_allows_archived_but_rejects_merged_source() -> Result<()> {
    let dir = tempdir()?;
    let data = dir.path().join("data");
    let mut library = Library::open(&data)?;
    let archived_id = add_game(&mut library, "Archived Game")?;
    let source_id = add_game(&mut library, "Merged Source")?;
    let target_id = add_game(&mut library, "Merged Target")?;

    let g1 = dir.path().join("g1.json");
    let g2 = dir.path().join("g2.json");
    fs::write(&g1, json_bytes(&walkthrough_v1()))?;
    fs::write(&g2, json_bytes(&walkthrough_v1_expanded()))?;

    library.import_guide(archived_id, &json_bytes(&walkthrough_v1()), GuideImportMode::Safe, false)?;
    library.guide_change(
        archived_id,
        GuideChange::SetEvent {
            event_id: "evt_a".to_owned(),
            status: EventStatus::Completed,
        },
    )?;
    library.set_archived(archived_id, true)?;
    let o = find_game_overview(&library, archived_id, true);
    assert_eq!(o.guide_kind.as_deref(), Some("walkthrough"));
    assert_eq!(o.guide_total_nodes, Some(2));
    assert_eq!(o.guide_completed_nodes, Some(1));
    drop(library);

    // CLI export and import work on archived game.
    let exported = dir.path().join("archived_export.json");
    let out = invoke_cli(
        &data,
        &[
            "guide",
            "export",
            "--game",
            &archived_id.to_string(),
            "--out",
            exported.to_str().unwrap(),
        ],
    );
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let out = invoke_cli(
        &data,
        &[
            "guide",
            "import",
            "--game",
            &archived_id.to_string(),
            "--file",
            g2.to_str().unwrap(),
        ],
    );
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));

    // Merge source -> target, then verify CLI rejects source_id for export and import.
    associate_game(
        &data,
        source_id,
        target_id,
        Some(game_launcher::InstallationChoice::Target),
    )?;
    let out_export = invoke_cli(
        &data,
        &[
            "guide",
            "export",
            "--game",
            &source_id.to_string(),
            "--out",
            dir.path().join("src.json").to_str().unwrap(),
        ],
    );
    assert!(!out_export.status.success());

    let out_import = invoke_cli(
        &data,
        &[
            "guide",
            "import",
            "--game",
            &source_id.to_string(),
            "--file",
            g1.to_str().unwrap(),
            "--json",
        ],
    );
    assert!(!out_import.status.success());
    let body: Value = serde_json::from_slice(&out_import.stdout)?;
    assert_eq!(body["ok"], false);
    Ok(())
}

// ---------------------------------------------------------------------------
// 6. CLI validate / export / import
// ---------------------------------------------------------------------------

#[test]
fn cli_guide_validate_handles_valid_invalid_missing_and_oversized() -> Result<()> {
    let dir = tempdir()?;
    let data = dir.path().join("data");

    // Valid
    let valid = dir.path().join("valid.json");
    fs::write(&valid, json_bytes(&walkthrough_v1()))?;
    let out = invoke_cli(&data, &["guide", "validate", "--file", valid.to_str().unwrap(), "--json"]);
    assert!(out.status.success());
    let body: Value = serde_json::from_slice(&out.stdout)?;
    assert_eq!(body["ok"], true);
    assert_eq!(body["errors"], json!([]));
    assert_eq!(body["summary"]["guide_kind"], "walkthrough");
    assert_eq!(body["summary"]["nodes"], 2);
    assert_eq!(body["summary"]["events"], 2);
    assert_eq!(body["summary"]["missables"], 1);

    // Invalid (dangling edge)
    let mut bad = walkthrough_v1();
    bad["walkthrough"]["edges"] = json!([{ "from": "ch1_start", "to": "missing_node" }]);
    let invalid = dir.path().join("invalid.json");
    fs::write(&invalid, json_bytes(&bad))?;
    let out = invoke_cli(
        &data,
        &["guide", "validate", "--file", invalid.to_str().unwrap(), "--json"],
    );
    assert!(!out.status.success());
    let body: Value = serde_json::from_slice(&out.stdout)?;
    assert_eq!(body["ok"], false);
    assert!(
        body["errors"]
            .as_array()
            .unwrap()
            .iter()
            .any(|e| e["code"] == ERR_DANGLING_REFERENCE),
        "{body}"
    );

    // Missing file
    let missing = dir.path().join("does_not_exist.json");
    let out = invoke_cli(
        &data,
        &["guide", "validate", "--file", missing.to_str().unwrap()],
    );
    assert!(!out.status.success());
    let out_json = invoke_cli(
        &data,
        &["guide", "validate", "--file", missing.to_str().unwrap(), "--json"],
    );
    assert!(!out_json.status.success());
    let body: Value = serde_json::from_slice(&out_json.stdout)?;
    assert_eq!(body["ok"], false);
    assert_eq!(body["errors"][0]["code"], "io_error");

    // Oversized (> 2 MiB)
    let oversized = dir.path().join("oversized.json");
    fs::write(&oversized, vec![b' '; MAX_FILE_BYTES + 1])?;
    let out = invoke_cli(
        &data,
        &["guide", "validate", "--file", oversized.to_str().unwrap(), "--json"],
    );
    assert!(!out.status.success());
    let body: Value = serde_json::from_slice(&out.stdout)?;
    assert_eq!(body["ok"], false);
    assert_eq!(body["errors"][0]["code"], ERR_FILE_TOO_LARGE);
    Ok(())
}

#[test]
fn cli_guide_export_import_dry_run_guardrail_flags_and_oversized() -> Result<()> {
    let dir = tempdir()?;
    let data = dir.path().join("data");
    let mut library = Library::open(&data)?;
    let game_id = add_game(&mut library, "CLI Guide Game")?;
    let gid = game_id.to_string();
    drop(library);

    // Export fails when game has no guide.
    let export_path = dir.path().join("nested").join("exported.json");
    let out = invoke_cli(
        &data,
        &["guide", "export", "--game", &gid, "--out", export_path.to_str().unwrap()],
    );
    assert!(!out.status.success());

    // Mutual exclusivity of --allow-progress-loss and --reset-progress.
    let f_v1 = dir.path().join("v1.json");
    fs::write(&f_v1, json_bytes(&walkthrough_v1()))?;
    let out = invoke_cli(
        &data,
        &[
            "guide",
            "import",
            "--game",
            &gid,
            "--file",
            f_v1.to_str().unwrap(),
            "--allow-progress-loss",
            "--reset-progress",
        ],
    );
    assert!(!out.status.success());

    // Oversized import returns file_too_large.
    let oversized = dir.path().join("oversized.json");
    fs::write(&oversized, vec![b' '; MAX_FILE_BYTES + 1])?;
    let out = invoke_cli(
        &data,
        &[
            "guide",
            "import",
            "--game",
            &gid,
            "--file",
            oversized.to_str().unwrap(),
            "--json",
        ],
    );
    assert!(!out.status.success());
    let body: Value = serde_json::from_slice(&out.stdout)?;
    assert_eq!(body["ok"], false);
    assert_eq!(body["errors"][0]["code"], ERR_FILE_TOO_LARGE);

    // --dry-run does not mutate DB.
    let out = invoke_cli(
        &data,
        &[
            "guide",
            "import",
            "--game",
            &gid,
            "--file",
            f_v1.to_str().unwrap(),
            "--dry-run",
            "--json",
        ],
    );
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let body: Value = serde_json::from_slice(&out.stdout)?;
    assert_eq!(body["ok"], true);
    assert_eq!(body["dry_run"], true);
    assert!(Library::open(&data)?.read_guide_view(game_id)?.is_none());

    // Real import v1.
    let out = invoke_cli(
        &data,
        &["guide", "import", "--game", &gid, "--file", f_v1.to_str().unwrap(), "--json"],
    );
    assert!(out.status.success());

    // Complete evt_a (completing ch1_start).
    {
        let mut lib = Library::open(&data)?;
        lib.guide_change(
            game_id,
            GuideChange::SetEvent {
                event_id: "evt_a".to_owned(),
                status: EventStatus::Completed,
            },
        )?;
    }

    // Export creates parent dir and writes raw guide JSON without progress fields.
    let out = invoke_cli(
        &data,
        &["guide", "export", "--game", &gid, "--out", export_path.to_str().unwrap()],
    );
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let exported_val: Value = serde_json::from_slice(&fs::read(&export_path)?)?;
    assert_eq!(exported_val["schema_version"], 1);
    assert!(exported_val.get("progress").is_none());
    assert!(exported_val["walkthrough"]["nodes"][0].get("status").is_none());
    assert!(exported_val["walkthrough"]["nodes"][0]["events"][0].get("status").is_none());

    // Safe update preserving IDs retains progress.
    let f_v2 = dir.path().join("v2.json");
    fs::write(&f_v2, json_bytes(&walkthrough_v1_expanded()))?;
    let out = invoke_cli(
        &data,
        &["guide", "import", "--game", &gid, "--file", f_v2.to_str().unwrap(), "--json"],
    );
    assert!(out.status.success());
    let body: Value = serde_json::from_slice(&out.stdout)?;
    assert_eq!(body["ok"], true);
    assert_eq!(body["reconciliation"]["matched_nodes"], 2);
    assert_eq!(body["reconciliation"]["added_nodes"], 1);
    assert_eq!(body["reconciliation"]["removed_completed_nodes"], 0);
    assert_eq!(Library::open(&data)?.read_guide_view(game_id)?.unwrap().completed_nodes, 1);

    // Guardrail blocks removing completed node/event (plain text AND --json).
    let f_loss = dir.path().join("loss.json");
    fs::write(&f_loss, json_bytes(&walkthrough_removed_first_node()))?;

    let out_plain = invoke_cli(
        &data,
        &["guide", "import", "--game", &gid, "--file", f_loss.to_str().unwrap()],
    );
    assert!(!out_plain.status.success());
    let stderr = String::from_utf8(out_plain.stderr)?;
    assert!(stderr.contains("ch1_start"), "missing node id in stderr: {stderr}");
    assert!(stderr.contains("evt_a"), "missing event id in stderr: {stderr}");
    assert!(
        stderr.contains(&format!("game-launcher guide export --game {gid} --out <path>")),
        "missing export hint in stderr: {stderr}"
    );

    let out_json = invoke_cli(
        &data,
        &["guide", "import", "--game", &gid, "--file", f_loss.to_str().unwrap(), "--json"],
    );
    assert!(!out_json.status.success());
    let body: Value = serde_json::from_slice(&out_json.stdout)?;
    assert_eq!(body["ok"], false);
    assert_eq!(body["error"], "progress_loss_blocked");
    assert_eq!(body["removed_completed_nodes"], 1);
    assert_eq!(body["removed_completed_events"], 1);
    assert_eq!(body["kind_changed"], false);
    assert_eq!(body["removed_completed_node_ids"], json!(["ch1_start"]));
    assert_eq!(body["removed_completed_event_ids"], json!(["evt_a"]));
    assert!(
        body["hint"]
            .as_str()
            .unwrap()
            .contains(&format!("game-launcher guide export --game {gid} --out <path>"))
    );

    // Also confirm dry-run on progress-loss guide fails safely without modifying DB.
    let out_dry_loss = invoke_cli(
        &data,
        &[
            "guide",
            "import",
            "--game",
            &gid,
            "--file",
            f_loss.to_str().unwrap(),
            "--dry-run",
            "--json",
        ],
    );
    assert!(!out_dry_loss.status.success());
    assert_eq!(Library::open(&data)?.read_guide_view(game_id)?.unwrap().total_nodes, 3);

    // Guardrail also blocks kind_changed (walkthrough -> reference).
    let f_ref = dir.path().join("ref.json");
    fs::write(&f_ref, json_bytes(&reference_guide("Ref Override")))?;
    let out_kind = invoke_cli(
        &data,
        &["guide", "import", "--game", &gid, "--file", f_ref.to_str().unwrap(), "--json"],
    );
    assert!(!out_kind.status.success());
    let body: Value = serde_json::from_slice(&out_kind.stdout)?;
    assert_eq!(body["error"], "progress_loss_blocked");
    assert_eq!(body["kind_changed"], true);

    // --allow-progress-loss proceeds and preserves remaining surviving completed IDs.
    {
        let mut lib = Library::open(&data)?;
        lib.guide_change(
            game_id,
            GuideChange::SetEvent {
                event_id: "evt_b".to_owned(),
                status: EventStatus::Completed,
            },
        )?;
    }
    let out_allow = invoke_cli(
        &data,
        &[
            "guide",
            "import",
            "--game",
            &gid,
            "--file",
            f_loss.to_str().unwrap(),
            "--allow-progress-loss",
            "--json",
        ],
    );
    assert!(out_allow.status.success(), "{}", String::from_utf8_lossy(&out_allow.stderr));
    let body: Value = serde_json::from_slice(&out_allow.stdout)?;
    assert_eq!(body["ok"], true);
    assert_eq!(body["progress_reset"], false);
    assert_eq!(body["reconciliation"]["removed_completed_nodes"], 1);
    let view = Library::open(&data)?.read_guide_view(game_id)?.unwrap();
    assert_eq!(view.total_nodes, 1);
    assert_eq!(view.completed_nodes, 1);

    // --reset-progress discards existing progress on walkthrough and increments reset_epoch.
    let out_reset_wt = invoke_cli(
        &data,
        &[
            "guide",
            "import",
            "--game",
            &gid,
            "--file",
            f_v2.to_str().unwrap(),
            "--reset-progress",
            "--json",
        ],
    );
    assert!(out_reset_wt.status.success(), "{}", String::from_utf8_lossy(&out_reset_wt.stderr));
    let body: Value = serde_json::from_slice(&out_reset_wt.stdout)?;
    assert_eq!(body["ok"], true);
    assert_eq!(body["progress_reset"], true);
    let view = Library::open(&data)?.read_guide_view(game_id)?.unwrap();
    assert_eq!(view.guide_kind, GuideKind::Walkthrough);
    assert_eq!(view.completed_nodes, 0);

    let conn = open_db(&data);
    let epoch: u64 = conn.query_row(
        "SELECT reset_epoch FROM guide_summaries LIMIT 1",
        [],
        |r| r.get(0),
    )?;
    assert_eq!(epoch, 1);
    drop(conn);

    // Switching to reference with --reset-progress also succeeds and increments reset_epoch again.
    let out_reset = invoke_cli(
        &data,
        &[
            "guide",
            "import",
            "--game",
            &gid,
            "--file",
            f_ref.to_str().unwrap(),
            "--reset-progress",
            "--json",
        ],
    );
    assert!(out_reset.status.success(), "{}", String::from_utf8_lossy(&out_reset.stderr));
    let body: Value = serde_json::from_slice(&out_reset.stdout)?;
    assert_eq!(body["ok"], true);
    assert_eq!(body["progress_reset"], true);
    let view = Library::open(&data)?.read_guide_view(game_id)?.unwrap();
    assert_eq!(view.guide_kind, GuideKind::Reference);

    let conn = open_db(&data);
    let epoch: u64 = conn.query_row(
        "SELECT reset_epoch FROM guide_summaries LIMIT 1",
        [],
        |r| r.get(0),
    )?;
    assert_eq!(epoch, 2);

    // Overwriting existing export file works cleanly.
    let out_export_2 = invoke_cli(
        &data,
        &["guide", "export", "--game", &gid, "--out", export_path.to_str().unwrap()],
    );
    assert!(out_export_2.status.success());
    let exported_ref: Value = serde_json::from_slice(&fs::read(&export_path)?)?;
    assert_eq!(exported_ref["guide_kind"], "reference");
    Ok(())
}
