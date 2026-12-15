#![cfg(windows)]
//! The reference window's content, layout and recovery, through `game_launcher::reference`.

use game_launcher::{
    Installation, Library,
    catalog::{Feature, Kind, Metadata, Scope, TextEntry, VersionData},
    reference::{self, Layout, Rect, Shortcut},
};

fn game(db: &mut Library, title: &str) -> i64 {
    db.add(
        title.into(),
        Installation {
            executable: std::env::current_exe().unwrap(),
            args: vec![],
            working_directory: None,
            save_directory: None,
        },
        None,
    )
    .unwrap()
    .id
}

fn resource(db: &mut Library, name: &str, game: Option<i64>) -> String {
    db.create_cheat(
        &Metadata {
            name: name.into(),
            author: "作者".into(),
            source_url: "https://example.org/".to_owned() + name,
            ..Default::default()
        },
        game,
    )
    .unwrap()
}

fn feature(original: &str, zh: &str, hotkey: &str) -> Feature {
    Feature {
        original: original.into(),
        zh: zh.into(),
        hotkey: hotkey.into(),
        note: "先读档".into(),
        source: "README".into(),
    }
}

fn version(db: &mut Library, resource: &str, release: &str, features: Vec<Feature>) -> String {
    db.append_cheat_version(
        resource,
        Kind::Link,
        &VersionData {
            release: release.into(),
            features,
            ..Default::default()
        },
    )
    .unwrap()
}

#[test]
fn a_sheet_lists_only_the_chosen_games_resources_at_their_default_version() {
    let dir = tempfile::tempdir().unwrap();
    let mut db = Library::open(dir.path()).unwrap();
    let first = game(&mut db, "第一款");
    let second = game(&mut db, "Second");
    let table = resource(&mut db, "表", Some(first));
    let old = version(&mut db, &table, "1", vec![feature("Infinite HP", "无限生命", "F1")]);
    version(&mut db, &table, "2", vec![feature("God Mode", "无敌", "F2")]);
    db.set_cheat_default(first, Scope::Local, Some(&old)).unwrap();
    let other = resource(&mut db, "别的游戏", Some(second));
    version(&mut db, &other, "9", vec![feature("Speed", "加速", "F9")]);
    resource(&mut db, "未关联", None);

    let sheet = reference::sheet(&db, first).unwrap();
    assert_eq!(sheet.game, first);
    assert_eq!(sheet.title, "第一款");
    let names: Vec<_> = sheet.resources.iter().map(|r| r.name.as_str()).collect();
    assert_eq!(names, ["表"]);
    let shown = sheet.resources[0].version.as_ref().unwrap();
    assert_eq!(shown.release, "1", "the default wins over the newest version");
    assert_eq!(shown.features[0].zh, "无限生命");
    assert_eq!(shown.features[0].original, "Infinite HP");
    assert_eq!(sheet.resources[0].source_url, "https://example.org/表");

    let sheet = reference::sheet(&db, second).unwrap();
    let names: Vec<_> = sheet.resources.iter().map(|r| r.name.as_str()).collect();
    assert_eq!(names, ["别的游戏"]);
}

#[test]
fn a_sheet_shows_personal_edits_and_copyable_text_and_skips_deleted_resources() {
    let dir = tempfile::tempdir().unwrap();
    let mut db = Library::open(dir.path()).unwrap();
    let id = game(&mut db, "游戏");
    let gone = resource(&mut db, "已删除", Some(id));
    version(&mut db, &gone, "1", vec![]);
    db.delete_cheat(&gone).unwrap();
    resource(&mut db, "仅链接", Some(id));
    let text = resource(&mut db, "秘籍", Some(id));
    let entry = |content: &str| TextEntry {
        category: "金钱".into(),
        name: "加钱".into(),
        content: content.into(),
        usage: "按 ~ 打开控制台".into(),
    };
    let base = db
        .append_cheat_version(
            &text,
            Kind::Text,
            &VersionData { text_entries: vec![entry("give gold 100")], ..Default::default() },
        )
        .unwrap();
    db.set_cheat_default(id, Scope::Shared, Some(&base)).unwrap();
    db.edit_text_version(&text, &base, &[entry("give gold 9999")]).unwrap();

    let sheet = reference::sheet(&db, id).unwrap();
    let names: Vec<_> = sheet.resources.iter().map(|r| r.name.as_str()).collect();
    assert_eq!(names, ["秘籍", "仅链接"], "default first, deleted left out");
    assert!(sheet.resources[0].default);
    let shown = sheet.resources[0].version.as_ref().unwrap();
    assert_eq!(shown.entries[0].content, "give gold 9999", "the saved edit, not its parent");
    assert_eq!(shown.entries[0].usage, "按 ~ 打开控制台");
    assert!(sheet.resources[1].version.is_none());
    assert!(reference::sheet(&db, 999).is_err());
}

#[test]
fn a_layout_survives_a_restart_and_a_damaged_file_falls_back_to_defaults() {
    let dir = tempfile::tempdir().unwrap();
    let fresh = Layout::load(dir.path());
    assert_eq!(fresh, Layout::default());
    assert_eq!(fresh.shortcut, Some(Shortcut { key: 112, ctrl: true, alt: true, shift: false }));
    assert_eq!(fresh.shortcut.unwrap().label(), "Ctrl+Alt+F1");
    assert!(fresh.on_top);

    let saved = Layout {
        rect: Some(Rect { x: -1800, y: 40, width: 420, height: 600 }),
        opacity: 0.6,
        on_top: false,
        shortcut: None,
        game: Some(7),
    };
    saved.save(dir.path()).unwrap();
    assert_eq!(Layout::load(dir.path()), saved);

    for bad in [
        Layout { opacity: 0.05, ..Layout::default() },
        Layout { rect: Some(Rect { x: 0, y: 0, width: 0, height: 600 }), ..Layout::default() },
    ] {
        assert!(bad.save(dir.path()).is_err());
    }
    assert_eq!(Layout::load(dir.path()), saved, "a rejected save keeps the last good layout");

    std::fs::write(dir.path().join("reference.json"), "{ not json").unwrap();
    assert_eq!(Layout::load(dir.path()), Layout::default());
}

#[test]
fn a_shortcut_must_be_distinct_and_must_not_take_the_screenshot_key() {
    let dir = tempfile::tempdir().unwrap();
    let key = |key, ctrl, alt, shift| Shortcut { key, ctrl, alt, shift };
    for good in [key(112, true, true, false), key(123, false, false, true), key(82, false, true, false)] {
        good.check(dir.path()).unwrap();
    }
    for bad in [key(82, false, false, false), key(82, false, false, true), key(20, true, false, false)] {
        assert!(bad.check(dir.path()).is_err(), "{}", bad.label());
    }
    // Screenshots default to a bare F12.
    let clash = key(123, false, false, false).check(dir.path()).unwrap_err();
    assert!(format!("{clash:#}").contains("截图"), "{clash:#}");
    std::fs::write(
        dir.path().join("screenshots.json"),
        r#"{"enabled":false,"key":123,"ctrl":false,"alt":false,"shift":false,"root":"C:/Shots","sound":true}"#,
    )
    .unwrap();
    key(123, false, false, false).check(dir.path()).unwrap();
}

#[test]
fn a_window_left_on_a_disconnected_monitor_comes_back_to_the_primary_one() {
    let primary = Rect { x: 0, y: 0, width: 1920, height: 1040 };
    let left = Rect { x: -2560, y: 0, width: 2560, height: 1400 };
    let size = (420, 640);
    let on_left = Rect { x: -1800, y: 40, width: 500, height: 700 };

    // First run: the top-right corner of the primary monitor, at the given size.
    assert_eq!(
        reference::recover(None, size, &[primary, left]),
        Rect { x: 1920 - 420 - 24, y: 24, width: 420, height: 640 }
    );
    // Still connected: kept exactly, even partly off-screen, as long as its top bar is reachable.
    assert_eq!(reference::recover(Some(on_left), size, &[primary, left]), on_left);
    let hanging = Rect { x: 1700, y: 900, width: 500, height: 700 };
    assert_eq!(reference::recover(Some(hanging), size, &[primary]), hanging);
    // Unplugged: back on the primary monitor, keeping its size.
    assert_eq!(
        reference::recover(Some(on_left), size, &[primary]),
        Rect { x: 1920 - 500 - 24, y: 24, width: 500, height: 700 }
    );
    // Only a sliver of the bar visible, or the bar above the screen: recovered too.
    let sliver = Rect { x: 1900, y: 100, width: 500, height: 700 };
    assert_eq!(reference::recover(Some(sliver), size, &[primary]).x, 1920 - 500 - 24);
    let above = Rect { x: 100, y: -690, width: 500, height: 700 };
    assert_eq!(reference::recover(Some(above), size, &[primary]).y, 24);
    // Larger than the remaining monitor: shrunk to fit.
    let huge = Rect { x: -2560, y: 0, width: 2500, height: 1400 };
    assert_eq!(
        reference::recover(Some(huge), size, &[primary]),
        Rect { x: 24, y: 24, width: 1920 - 48, height: 1040 - 48 }
    );
    // No monitor reported: leave the saved place alone rather than guess.
    assert_eq!(reference::recover(Some(on_left), size, &[]), on_left);
}

#[test]
fn screenshots_cannot_take_the_reference_toggle_key() {
    let dir = tempfile::tempdir().unwrap();
    let settings = |key: u8, ctrl: bool, alt: bool| -> game_launcher::screenshots::Settings {
        serde_json::from_value(serde_json::json!({
            "enabled": true, "key": key, "ctrl": ctrl, "alt": alt, "shift": false,
            "root": dir.path(), "sound": false,
        }))
        .unwrap()
    };
    let clash = settings(112, true, true).save(dir.path()).unwrap_err();
    assert!(format!("{clash:#}").contains("速查"), "{clash:#}");
    settings(113, true, true).save(dir.path()).unwrap();
    Layout { shortcut: None, ..Layout::default() }.save(dir.path()).unwrap();
    settings(112, true, true).save(dir.path()).unwrap();
}
