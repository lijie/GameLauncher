//! Reference window commands ported from `desktop/src/reference.rs`.
//!
//! The core `game_launcher::reference` decides what the window shows and how
//! its layout is stored; these helpers wrap it for the `Desktop` methods in
//! `lib.rs`. The window itself (show/hide, always-on-top, dragging) and the
//! global toggle key are driven by TSX through nsh.

use anyhow::Result;
use game_launcher::{
    Library,
    reference::{self, Layout, Shortcut},
};
use serde_json::{Value, json};
use std::path::Path;

/// The persisted layout: opacity, pin state, toggle key and followed game.
pub fn state(directory: &Path) -> Result<Value> {
    Ok(serde_json::to_value(Layout::load(directory))?)
}

/// Remembers the game the window shows; `None` clears it.
pub fn choose(directory: &Path, game: Option<i64>) -> Result<Value> {
    let mut layout = Layout::load(directory);
    layout.game = game;
    layout.save(directory)?;
    Ok(serde_json::to_value(layout)?)
}

/// Rejects a toggle key the launcher cannot use, such as the screenshot key.
pub fn check_shortcut(directory: &Path, shortcut: Option<Shortcut>) -> Result<()> {
    if let Some(shortcut) = shortcut {
        shortcut.check(directory)?;
    }
    Ok(())
}

/// Saves the look and the toggle key once validated.
pub fn configure(
    directory: &Path,
    opacity: f64,
    on_top: bool,
    shortcut: Option<Shortcut>,
) -> Result<Value> {
    let mut layout = Layout::load(directory);
    layout.opacity = opacity;
    layout.on_top = on_top;
    layout.shortcut = shortcut;
    layout.validate()?;
    check_shortcut(directory, shortcut)?;
    layout.save(directory)?;
    Ok(serde_json::to_value(layout)?)
}

/// Everything the window shows for `game`.
pub fn sheet(directory: &Path, game: i64) -> Result<Value> {
    let library = Library::open(directory)?;
    Ok(serde_json::to_value(reference::sheet(&library, game)?)?)
}

/// Games the window can switch to: the library without archived entries.
pub fn games(directory: &Path) -> Result<Value> {
    let library = Library::open(directory)?;
    let entries: Vec<Value> = library
        .browse(false, false)?
        .into_iter()
        .map(|game| json!({ "id": game.id, "title": game.title }))
        .collect();
    Ok(serde_json::to_value(entries)?)
}

/// Whether the foreground app runs Direct3D exclusive fullscreen, which covers
/// every ordinary window including the reference window.
#[cfg(windows)]
pub fn exclusive_fullscreen() -> bool {
    /// `QUERY_USER_NOTIFICATION_STATE::QUNS_RUNNING_D3D_FULL_SCREEN`.
    const RUNNING_D3D_FULL_SCREEN: u32 = 3;
    #[link(name = "shell32")]
    unsafe extern "system" {
        fn SHQueryUserNotificationState(state: *mut u32) -> i32;
    }
    let mut state = 0u32;
    // SAFETY: `state` is a valid out pointer for the duration of the call.
    let result = unsafe { SHQueryUserNotificationState(&mut state) };
    result == 0 && state == RUNNING_D3D_FULL_SCREEN
}

#[cfg(not(windows))]
pub fn exclusive_fullscreen() -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use game_launcher::{
        Installation,
        catalog::{Kind, Metadata, Scope, TextEntry, VersionData},
        screenshots,
    };

    fn shortcut(key: u8, ctrl: bool, alt: bool, shift: bool) -> Shortcut {
        Shortcut {
            key,
            ctrl,
            alt,
            shift,
        }
    }

    fn add_game(db: &mut Library, dir: &Path, title: &str) -> Result<i64> {
        let exe = dir.join(format!("{title}.exe"));
        std::fs::write(&exe, "one")?;
        Ok(db
            .add(
                title.into(),
                Installation {
                    executable: exe,
                    args: vec![],
                    working_directory: None,
                    save_directory: None,
                },
                None,
            )?
            .id)
    }

    #[test]
    fn missing_or_damaged_layout_falls_back_to_defaults() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let value = state(dir.path())?;
        assert_eq!(value["opacity"], 0.92);
        assert_eq!(value["on_top"], true);
        assert_eq!(value["game"], Value::Null);
        assert_eq!(value["shortcut"]["key"], 112);
        assert_eq!(value["shortcut"]["ctrl"], true);
        assert_eq!(value["shortcut"]["alt"], true);
        assert_eq!(value["shortcut"]["shift"], false);

        std::fs::write(dir.path().join("reference.json"), "{not json")?;
        assert_eq!(state(dir.path())?["opacity"], 0.92);
        Ok(())
    }

    #[test]
    fn configure_persists_look_and_toggle_key_and_validates_them() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let saved = configure(dir.path(), 0.5, false, Some(shortcut(113, true, false, true)))?;
        assert_eq!(saved["opacity"], 0.5);
        assert_eq!(saved["on_top"], false);
        assert_eq!(saved["shortcut"]["key"], 113);
        assert_eq!(saved["shortcut"]["ctrl"], true);
        assert_eq!(saved["shortcut"]["alt"], false);
        assert_eq!(saved["shortcut"]["shift"], true);
        assert_eq!(state(dir.path())?, saved, "the layout is reloaded from disk");

        // Turning the toggle key off is remembered as null.
        let off = configure(dir.path(), 0.92, true, None)?;
        assert_eq!(off["shortcut"], Value::Null);

        let low = configure(dir.path(), 0.29, true, None).unwrap_err();
        assert!(low.to_string().contains("透明度须在 30% 到 100% 之间"));
        let high = configure(dir.path(), 1.01, true, None).unwrap_err();
        assert!(high.to_string().contains("透明度须在 30% 到 100% 之间"));
        // A letter key needs Ctrl or Alt so typing never triggers it.
        let invalid = configure(dir.path(), 0.5, true, Some(shortcut(65, false, false, false))).unwrap_err();
        assert!(
            invalid
                .to_string()
                .contains("请选择功能键，或使用 Ctrl/Alt 搭配字母或数字")
        );
        // A rejected configure leaves the saved layout as it was.
        assert_eq!(state(dir.path())?["shortcut"], Value::Null);
        Ok(())
    }

    #[test]
    fn a_toggle_key_matching_the_screenshot_key_is_rejected() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let toggle = shortcut(120, true, true, false);
        // The screenshot settings are on with the same key.
        let root = dir.path().join("shots");
        let shots = json!({
            "enabled": true,
            "key": 120,
            "ctrl": true,
            "alt": true,
            "shift": false,
            "root": root,
            "sound": true,
        });
        std::fs::write(dir.path().join("screenshots.json"), shots.to_string())?;
        assert!(screenshots::Settings::load(dir.path()).is_ok());

        let error = check_shortcut(dir.path(), Some(toggle)).unwrap_err();
        assert!(error.to_string().contains("Ctrl+Alt+F9 已是截图快捷键，请换一个"));
        let error = configure(dir.path(), 0.92, true, Some(toggle)).unwrap_err();
        assert!(error.to_string().contains("已是截图快捷键，请换一个"));
        // Another key is fine.
        check_shortcut(dir.path(), Some(shortcut(121, true, true, false)))?;
        check_shortcut(dir.path(), None)?;
        Ok(())
    }

    #[test]
    fn choose_remembers_the_game_shown() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let layout = choose(dir.path(), Some(7))?;
        assert_eq!(layout["game"], 7);
        assert_eq!(state(dir.path())?["game"], 7);
        let cleared = choose(dir.path(), None)?;
        assert_eq!(cleared["game"], Value::Null);
        assert_eq!(state(dir.path())?["game"], Value::Null);
        Ok(())
    }

    #[test]
    fn games_lists_only_unarchived_entries() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let mut db = Library::open(dir.path())?;
        let alpha = add_game(&mut db, dir.path(), "Alpha")?;
        let beta = add_game(&mut db, dir.path(), "Beta")?;
        db.set_archived(beta, true)?;
        drop(db);

        let list = games(dir.path())?;
        let entries = list.as_array().expect("an array of games");
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0]["id"], alpha);
        assert_eq!(entries[0]["title"], "Alpha");
        Ok(())
    }

    #[test]
    fn sheet_shows_only_the_games_resources_with_its_default_version() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let mut db = Library::open(dir.path())?;
        let alpha = add_game(&mut db, dir.path(), "Alpha")?;
        let beta = add_game(&mut db, dir.path(), "Beta")?;
        let metadata = |name: &str, kind: Kind| Metadata {
            name: name.into(),
            kind,
            ..Default::default()
        };
        let mine = db.create_cheat(&metadata("我的秘籍", Kind::Text), Some(alpha))?;
        let _other = db.create_cheat(&metadata("别人的秘籍", Kind::Text), Some(beta))?;
        let entry = TextEntry {
            category: "金钱".into(),
            name: "加钱".into(),
            content: "give 100".into(),
            usage: "控制台".into(),
        };
        let first = db.append_cheat_version(
            &mine,
            Kind::Text,
            &VersionData {
                release: "1.0".into(),
                text_entries: vec![entry.clone()],
                ..Default::default()
            },
        )?;
        let second = db.append_cheat_version(
            &mine,
            Kind::Text,
            &VersionData {
                release: "2.0".into(),
                instructions: "先开控制台".into(),
                ..Default::default()
            },
        )?;
        drop(db);

        // With no default the newest version is shown.
        let fresh = sheet(dir.path(), alpha)?;
        assert_eq!(fresh["game"], alpha);
        assert_eq!(fresh["title"], "Alpha");
        let resources = fresh["resources"].as_array().expect("resources");
        assert_eq!(resources.len(), 1);
        assert_eq!(resources[0]["id"], mine);
        assert_eq!(resources[0]["name"], "我的秘籍");
        assert_eq!(resources[0]["default"], false);
        assert_eq!(resources[0]["version"]["id"], second);

        let mut db = Library::open(dir.path())?;
        db.set_cheat_default(alpha, Scope::Local, Some(&first))?;
        drop(db);
        let chosen = sheet(dir.path(), alpha)?;
        let resources = chosen["resources"].as_array().expect("resources");
        assert_eq!(resources[0]["default"], true);
        assert_eq!(resources[0]["version"]["id"], first);
        assert_eq!(resources[0]["version"]["entries"][0], json!(entry));
        Ok(())
    }
}
