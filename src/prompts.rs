//! The six Agent prompt templates shipped with the release, and the fields the launcher fills.
//!
//! Each template is embedded from `docs/prompts/` at compile time and the same files ship in the
//! release archive, so the GUI, the CLI and the packaged copy stay one source.
use crate::authors::FavoriteAuthor;
use crate::catalog::{Kind, Resource, Version};
use serde::{Deserialize, Serialize};

/// Shown where the launcher knows nothing, so an Agent never invents a version or a channel.
pub const UNKNOWN: &str = "未提供";

/// The default search preference. Favourite authors are appended by [`preferences`]; the player
/// can still edit the filled field before copying.
pub const DEFAULT_PREFERENCES: &str =
    "默认偏好：Trainer、CT、内置秘籍；中英文；优先原作者与免费资源；收集快捷键并提供翻译；列出多个候选。";

/// The default preference plus the player's favourite authors in their chosen order, with the
/// homepage, how many resources each has, the rating and any note. Empty favourites keep the
/// default alone, so the prompt is unchanged for players who never favourited anyone.
pub fn preferences(authors: &[FavoriteAuthor]) -> String {
    if authors.is_empty() {
        return DEFAULT_PREFERENCES.into();
    }
    let mut text = format!("{DEFAULT_PREFERENCES}\n优先作者（按此顺序）：");
    for (number, author) in authors.iter().enumerate() {
        let mut parts = vec![author.name.clone()];
        if !author.homepage.trim().is_empty() {
            parts.push(format!("主页 {}", author.homepage.trim()));
        }
        parts.push(format!("{} 份资源", author.count));
        parts.push(format!("评价 {}/5", author.rating));
        if !author.website.trim().is_empty() {
            parts.push(format!("网站 {}", author.website.trim()));
        }
        if !author.notes.trim().is_empty() {
            parts.push(author.notes.trim().to_owned());
        }
        text.push_str(&format!("\n{}. {}", number + 1, parts.join(" · ")));
    }
    text
}

pub struct Template {
    pub id: &'static str,
    /// The Markdown shipped in `docs/prompts/`.
    pub body: &'static str,
}

impl Template {
    const fn new(id: &'static str, body: &'static str) -> Self {
        Self { id, body }
    }

    /// The heading the template opens with, used as its label.
    pub fn title(&self) -> &'static str {
        self.body
            .lines()
            .find_map(|line| line.strip_prefix("# "))
            .map(str::trim)
            .unwrap_or(self.id)
    }

    pub fn file(&self) -> String {
        format!("{}.md", self.id)
    }
}

pub const TEMPLATES: [Template; 6] = [
    Template::new(
        "find-game-cheats",
        include_str!("../docs/prompts/find-game-cheats.md"),
    ),
    Template::new(
        "find-missing-cheats",
        include_str!("../docs/prompts/find-missing-cheats.md"),
    ),
    Template::new(
        "update-game-cheats",
        include_str!("../docs/prompts/update-game-cheats.md"),
    ),
    Template::new(
        "organize-local-cheats",
        include_str!("../docs/prompts/organize-local-cheats.md"),
    ),
    Template::new(
        "translate-game-cheats",
        include_str!("../docs/prompts/translate-game-cheats.md"),
    ),
    Template::new(
        "verify-cheat-sources",
        include_str!("../docs/prompts/verify-cheat-sources.md"),
    ),
];

pub fn find(id: &str) -> Option<&'static Template> {
    TEMPLATES.iter().find(|t| t.id == id)
}

/// What the launcher fills into a template. An empty field is reported as [`UNKNOWN`].
#[derive(Debug, Default, Clone, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase", deny_unknown_fields)]
pub struct Fields {
    pub game_name_zh: String,
    pub game_name: String,
    pub channel: String,
    pub platform: String,
    pub exe_name: String,
    pub game_version: String,
    pub resources: String,
    pub preferences: String,
    pub missing_games: String,
    pub directory: String,
}

/// One list of fields drives the reads and the writes, so a name cannot be handled on one side
/// and forgotten on the other.
macro_rules! field_slots {
    ($read:ident, $write:ident) => {
        fn $read(&self, name: &str) -> Option<&String> {
            Some(match name {
                "gameNameZh" => &self.game_name_zh,
                "gameName" => &self.game_name,
                "channel" => &self.channel,
                "platform" => &self.platform,
                "exeName" => &self.exe_name,
                "gameVersion" => &self.game_version,
                "resources" => &self.resources,
                "preferences" => &self.preferences,
                "missingGames" => &self.missing_games,
                "directory" => &self.directory,
                _ => return None,
            })
        }

        fn $write(&mut self, name: &str) -> Option<&mut String> {
            Some(match name {
                "gameNameZh" => &mut self.game_name_zh,
                "gameName" => &mut self.game_name,
                "channel" => &mut self.channel,
                "platform" => &mut self.platform,
                "exeName" => &mut self.exe_name,
                "gameVersion" => &mut self.game_version,
                "resources" => &mut self.resources,
                "preferences" => &mut self.preferences,
                "missingGames" => &mut self.missing_games,
                "directory" => &mut self.directory,
                _ => return None,
            })
        }
    };
}

impl Fields {
    /// Every placeholder name with the form label the GUI shows beside it.
    pub const NAMES: [(&'static str, &'static str); 10] = [
        ("gameNameZh", "游戏中文名"),
        ("gameName", "游戏英文名"),
        ("channel", "渠道或商店"),
        ("platform", "平台"),
        ("exeName", "启动程序名"),
        ("gameVersion", "已知游戏版本"),
        ("resources", "已有资源摘要"),
        ("preferences", "搜索偏好"),
        ("missingGames", "未收录清单"),
        ("directory", "用户限定的本地目录"),
    ];

    field_slots!(slot, slot_mut);

    /// Sets one field by placeholder name, for `--field name=value`. False when the name is not
    /// a field, so a typo is refused rather than ignored.
    pub fn set(&mut self, name: &str, value: &str) -> bool {
        match self.slot_mut(name) {
            Some(slot) => {
                slot.clear();
                slot.push_str(value);
                true
            }
            None => false,
        }
    }

    /// Applies values by placeholder name. Only the names given are touched, so an explicit empty
    /// value clears a field (it then reads as [`UNKNOWN`]) without the untouched ones changing.
    pub fn overlay(&mut self, values: &[(String, String)]) -> Result<(), String> {
        for (name, value) in values {
            let slot = self.slot_mut(name).ok_or_else(|| format!("未知字段 {name}"))?;
            slot.clear();
            slot.push_str(value);
        }
        Ok(())
    }

    fn value(&self, name: &str) -> Option<&str> {
        let value = self.slot(name)?;
        Some(if value.trim().is_empty() {
            UNKNOWN
        } else {
            value.as_str()
        })
    }
}

fn kind_label(kind: Kind) -> &'static str {
    match kind {
        Kind::Ct => "CT",
        Kind::Trainer => "Trainer",
        Kind::Text => "文本秘籍",
        Kind::Link => "仅链接",
    }
}

/// A game name is only a hint: a title written with Chinese fills the Chinese name, anything else
/// the English one. Both stay editable, since a translated title is not the store's name.
pub fn name_field(fields: &mut Fields, title: &str) {
    let cjk = title
        .chars()
        .any(|c| matches!(c as u32, 0x3400..=0x9FFF | 0xF900..=0xFAFF));
    if cjk {
        fields.game_name_zh = title.into();
    } else {
        fields.game_name = title.into();
    }
}

/// One resource as the summary reads it: what it is, which version is current, how many features
/// it has, and who made it. Wording an Agent can compare without opening the library.
pub fn resource_line(resource: &Resource, current: Option<&Version>) -> String {
    let m = &resource.metadata;
    let mut parts = vec![
        format!("{}（{}）", m.name, kind_label(m.kind)),
        format!("ID {}", resource.id),
    ];
    if let Some(v) = current {
        let release = if v.data.release.trim().is_empty() {
            "未标版本".to_owned()
        } else {
            v.data.release.clone()
        };
        parts.push(release);
        parts.push(format!(
            "{} 项功能",
            v.data.features.len() + v.data.text_entries.len()
        ));
        if !v.data.game_version.trim().is_empty() {
            parts.push(format!("适用 {}", v.data.game_version));
        }
    } else {
        parts.push("暂无版本".to_owned());
    }
    if !m.author.trim().is_empty() {
        parts.push(m.author.clone());
    }
    parts.join(" · ")
}

/// Replaces every known placeholder in one pass. An unknown placeholder is left as written, so a
/// template edited by hand still reads as intended.
pub fn fill(template: &Template, fields: &Fields) -> String {
    let mut out = String::with_capacity(template.body.len() + 256);
    let mut rest = template.body;
    while let Some(start) = rest.find("{{") {
        out.push_str(&rest[..start]);
        let after = &rest[start + 2..];
        let Some(end) = after.find("}}") else {
            out.push_str(&rest[start..]);
            return out;
        };
        match fields.value(&after[..end]) {
            Some(value) => out.push_str(value),
            None => out.push_str(&rest[start..start + 2 + end + 2]),
        }
        rest = &after[end + 2..];
    }
    out.push_str(rest);
    out
}

/// Every placeholder a template uses, in the order it appears.
pub fn placeholders(body: &str) -> Vec<&str> {
    let mut names = Vec::new();
    let mut rest = body;
    while let Some(start) = rest.find("{{") {
        let after = &rest[start + 2..];
        let Some(end) = after.find("}}") else { break };
        let name = &after[..end];
        if !names.contains(&name) {
            names.push(name);
        }
        rest = &after[end + 2..];
    }
    names
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_shipped_template_fills_without_leaving_known_placeholders() {
        let fields = Fields {
            game_name_zh: "示例游戏".into(),
            game_name: "Example Game".into(),
            channel: "Steam".into(),
            platform: "Windows".into(),
            exe_name: "Game.exe".into(),
            game_version: "1.03".into(),
            resources: "未收录".into(),
            preferences: DEFAULT_PREFERENCES.into(),
            missing_games: "《乙》".into(),
            directory: r"D:\Cheats".into(),
        };
        for template in &TEMPLATES {
            assert!(!template.title().is_empty(), "{}", template.id);
            assert_eq!(template.file(), format!("{}.md", template.id));
            for name in placeholders(template.body) {
                assert!(fields.value(name).is_some(), "{} 的 {name}", template.id);
            }
            let text = fill(template, &fields);
            assert!(!text.contains("{{"), "{}", template.id);
            assert!(text.contains("Example Game"), "{}", template.id);
            assert!(text.contains(DEFAULT_PREFERENCES), "{}", template.id);
        }
    }

    #[test]
    fn empty_fields_read_as_unknown_and_provided_values_win() {
        let mut fields = Fields::default();
        assert_eq!(fields.value("gameVersion"), Some(UNKNOWN));
        fields.game_version = "    ".into();
        assert_eq!(fields.value("gameVersion"), Some(UNKNOWN));
        fields
            .overlay(&[("gameVersion".into(), "1.0".into())])
            .unwrap();
        assert_eq!(fields.value("gameVersion"), Some("1.0"));
        // An untouched field keeps whatever it had.
        assert_eq!(fields.value("gameName"), Some(UNKNOWN));
        // A provided but empty value clears the field instead of leaving the old one.
        fields
            .overlay(&[("gameVersion".into(), String::new())])
            .unwrap();
        assert_eq!(fields.value("gameVersion"), Some(UNKNOWN));
        assert_eq!(fields.value("notAField"), None);
        assert_eq!(
            fields.overlay(&[("nope".into(), "x".into())]),
            Err("未知字段 nope".into())
        );
        fields
            .overlay(&[("gameVersion".into(), "1.0".into())])
            .unwrap();
        let text = fill(&find("find-game-cheats").unwrap(), &fields);
        assert!(text.contains("已知游戏版本：1.0"));
        assert!(!text.contains("我最喜欢的游戏"));
    }

    #[test]
    fn a_hand_edited_placeholder_stays_readable() {
        let template = Template::new("custom", "版本 {{gameVersion}} / {{unknown}} / {{");
        let text = fill(&template, &Fields::default());
        assert_eq!(text, format!("版本 {UNKNOWN} / {{{{unknown}}}} / {{{{"));
        assert_eq!(placeholders(template.body), ["gameVersion", "unknown"]);
    }

    #[test]
    fn ids_are_unique_and_match_the_file_names_the_spec_lists() {
        let ids: Vec<_> = TEMPLATES.iter().map(|t| t.id).collect();
        for (i, id) in ids.iter().enumerate() {
            assert!(!ids[..i].contains(id), "{id}");
        }
        assert_eq!(
            ids,
            [
                "find-game-cheats",
                "find-missing-cheats",
                "update-game-cheats",
                "organize-local-cheats",
                "translate-game-cheats",
                "verify-cheat-sources",
            ]
        );
        assert!(find("missing").is_none());
    }
}
