//! The reference window: what it shows for one game, and where it sits on this device.
//!
//! The window is an ordinary always-on-top window. It never injects into a game, so a game in
//! exclusive fullscreen covers it; the window says so instead of pretending otherwise.

use crate::{
    EntryDetails, Library,
    catalog::{Feature, Kind, SourceStatus, TextEntry, Version},
};
use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};
use std::{fs, path::Path};

/// Everything the window shows for one game. Built only from resources associated with that
/// game, so switching games never mixes in another game's cheats.
#[derive(Debug, Serialize)]
pub struct Sheet {
    pub game: i64,
    pub title: String,
    pub resources: Vec<SheetResource>,
}

#[derive(Debug, Serialize)]
pub struct SheetResource {
    pub id: String,
    pub name: String,
    pub kind: Kind,
    pub author: String,
    pub source_url: String,
    pub source_status: SourceStatus,
    pub notes: String,
    /// Whether `version` is this game's default.
    pub default: bool,
    /// `None` for a link that has no version yet.
    pub version: Option<SheetVersion>,
}

#[derive(Debug, Serialize)]
pub struct SheetVersion {
    pub id: String,
    pub release: String,
    pub game_version: String,
    pub instructions: String,
    pub features: Vec<Feature>,
    pub entries: Vec<TextEntry>,
}

/// The newest personal edit derived from `base`, so a saved edit stays visible under a default.
/// Mirrors `latestEdit` on the cheats page.
fn latest_edit<'a>(versions: &'a [Version], base: &'a Version) -> &'a Version {
    let mut latest = base;
    for version in versions {
        let mut parent = version.data.parent_id.as_deref();
        while let Some(id) = parent.filter(|id| *id != base.id) {
            parent = versions
                .iter()
                .find(|v| v.id == id)
                .and_then(|v| v.data.parent_id.as_deref());
        }
        if parent == Some(base.id.as_str()) {
            latest = version;
        }
    }
    latest
}

pub fn sheet(library: &Library, game: i64) -> Result<Sheet> {
    let title = match library.entry_details(game)? {
        EntryDetails::Installed(details) => details.title,
        EntryDetails::Uninstalled { title, .. } => title,
    };
    let entry = library.shared_entry_id(game)?;
    let defaults = library.cheat_defaults(game)?;
    let chosen = defaults.effective();
    let mut resources = Vec::new();
    for resource in library.cheat_resources()? {
        if resource.entry_id.as_deref() != Some(entry.as_str()) {
            continue;
        }
        let versions = library.cheat_versions(&resource.id)?;
        let base = versions.iter().find(|v| Some(v.id.as_str()) == chosen);
        let shown = match base {
            Some(base) => Some(latest_edit(&versions, base)),
            None => versions.last(),
        };
        let metadata = resource.metadata;
        resources.push(SheetResource {
            id: resource.id,
            name: metadata.name,
            kind: metadata.kind,
            author: metadata.author,
            source_url: metadata.source_url,
            source_status: metadata.source_status,
            notes: metadata.notes,
            default: base.is_some(),
            version: shown.map(|v| SheetVersion {
                id: v.id.clone(),
                release: v.data.release.clone(),
                game_version: v.data.game_version.clone(),
                instructions: v.data.instructions.clone(),
                features: v.data.features.clone(),
                entries: v.data.text_entries.clone(),
            }),
        });
    }
    // The default resource first; the rest keep the order they were collected in.
    resources.sort_by_key(|r| !r.default);
    Ok(Sheet {
        game,
        title,
        resources,
    })
}

/// The window's place and look on this device. Never synced: monitors differ per device.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Layout {
    /// Outer position and size in physical pixels. `None` until the window first moves.
    pub rect: Option<Rect>,
    /// Window opacity, from `MIN_OPACITY` to 1.
    pub opacity: f64,
    pub on_top: bool,
    /// `None` turns the global toggle off.
    pub shortcut: Option<Shortcut>,
    /// The game shown last, so the toggle reopens it.
    pub game: Option<i64>,
}

pub const MIN_OPACITY: f64 = 0.3;
const FILE: &str = "reference.json";

impl Default for Layout {
    fn default() -> Self {
        Self {
            rect: None,
            opacity: 0.92,
            on_top: true,
            shortcut: Some(Shortcut {
                key: 112,
                ctrl: true,
                alt: true,
                shift: false,
            }),
            game: None,
        }
    }
}

impl Layout {
    /// A missing or damaged file gives the defaults: a lost layout must not block the window.
    pub fn load(data: &Path) -> Self {
        fs::read(data.join(FILE))
            .ok()
            .and_then(|bytes| serde_json::from_slice::<Self>(&bytes).ok())
            .filter(|layout| layout.validate().is_ok())
            .unwrap_or_default()
    }

    pub fn validate(&self) -> Result<()> {
        ensure!(
            (MIN_OPACITY..=1.0).contains(&self.opacity),
            "透明度须在 {}% 到 100% 之间",
            MIN_OPACITY * 100.0
        );
        if let Some(rect) = self.rect {
            ensure!(rect.width > 0 && rect.height > 0, "窗口尺寸无效");
        }
        if let Some(shortcut) = self.shortcut {
            shortcut.validate()?;
        }
        Ok(())
    }

    pub fn save(&self, data: &Path) -> Result<()> {
        self.validate()?;
        let mut temp = tempfile::NamedTempFile::new_in(data)?;
        serde_json::to_writer(&mut temp, self)?;
        temp.persist(data.join(FILE))?;
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

/// A global key: a Windows virtual-key code and its modifiers, the same shape screenshots use.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Shortcut {
    pub key: u8,
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
}

impl Shortcut {
    /// A function key alone, or Ctrl/Alt with a letter or digit, so typing never triggers it.
    pub(crate) fn validate(&self) -> Result<()> {
        ensure!(
            matches!(self.key, 112..=135)
                || ((self.ctrl || self.alt) && matches!(self.key, 48..=57 | 65..=90)),
            "请选择功能键，或使用 Ctrl/Alt 搭配字母或数字"
        );
        Ok(())
    }

    /// Rejects keys the launcher itself already uses. Keys other programs hold are only found
    /// when the desktop registers the shortcut.
    pub fn check(&self, data: &Path) -> Result<()> {
        self.validate()?;
        if let Some(key) = crate::screenshots::Settings::load(data)?.hotkey() {
            ensure!(
                key != *self,
                "{} 已是截图快捷键，请换一个",
                self.label()
            );
        }
        Ok(())
    }

    pub fn label(&self) -> String {
        let mut parts = Vec::new();
        for (held, name) in [(self.ctrl, "Ctrl"), (self.alt, "Alt"), (self.shift, "Shift")] {
            if held {
                parts.push(name.to_owned());
            }
        }
        parts.push(match self.key {
            112..=135 => format!("F{}", self.key - 111),
            key => char::from(key).to_string(),
        });
        parts.join("+")
    }
}

/// Gap from the edges of the work area when the launcher places the window itself.
const MARGIN: i32 = 24;

/// Where to show the window. `monitors` are the work areas of the connected monitors, primary
/// first, in physical pixels. A saved place is kept while its top bar can still be grabbed;
/// otherwise, typically after a second monitor was unplugged, the window returns to the
/// top-right corner of the primary monitor at its saved size, shrunk to fit if needed.
pub fn recover(saved: Option<Rect>, size: (u32, u32), monitors: &[Rect]) -> Rect {
    let Some(primary) = monitors.first() else {
        return saved.unwrap_or(Rect { x: MARGIN, y: MARGIN, width: size.0, height: size.1 });
    };
    if let Some(rect) = saved
        && monitors.iter().any(|monitor| grabbable(rect, *monitor))
    {
        return rect;
    }
    let (width, height) = saved.map_or(size, |rect| (rect.width, rect.height));
    let fit = |wanted: u32, room: u32| wanted.min(room.saturating_sub(2 * MARGIN as u32)).max(1);
    let (width, height) = (fit(width, primary.width), fit(height, primary.height));
    Rect {
        x: (primary.x + primary.width as i32 - width as i32 - MARGIN).max(primary.x + MARGIN),
        y: primary.y + MARGIN,
        width,
        height,
    }
}

/// Whether enough of the window's top bar lies on `monitor` to drag it with the mouse.
fn grabbable(rect: Rect, monitor: Rect) -> bool {
    const BAR: i64 = 32;
    let overlap = |start: i64, length: i64, other: i64, other_length: i64| {
        (start + length).min(other + other_length) - start.max(other)
    };
    overlap(rect.x.into(), rect.width.into(), monitor.x.into(), monitor.width.into()) >= 64
        && overlap(rect.y.into(), BAR, monitor.y.into(), monitor.height.into()) >= 16
}
