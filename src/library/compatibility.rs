//! Compatibility between a resource version and the game build on this device. The player's mark
//! is kept locally with the version and executable fingerprint it was made against. A source that
//! still works, a hash that only proves the original, and a favourite author never prove
//! compatibility; only the player and the observed game build do.
use super::Library;
use crate::session::unix_ms;
use anyhow::{Result, ensure};
use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::io::Read;
use std::path::PathBuf;
use std::fs;

/// Version 16: each player's compatibility mark, kept against the game build it names.
pub(super) fn migrate(db: &rusqlite::Connection) -> Result<()> {
    db.execute_batch(
        "CREATE TABLE cheat_verifications (
            version_id TEXT NOT NULL REFERENCES cheat_versions(id) ON DELETE CASCADE,
            game_id INTEGER NOT NULL REFERENCES games(id) ON DELETE CASCADE,
            state TEXT NOT NULL CHECK(state IN ('verified','invalid')),
            game_version TEXT NOT NULL,
            game_fingerprint TEXT,
            verified_unix_ms INTEGER NOT NULL,
            PRIMARY KEY(version_id, game_id)
         );
         PRAGMA user_version = 16;",
    )?;
    Ok(())
}

/// What the player (or the absence of a mark) says about a version, before the game build is
/// taken into account.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CompatibilityState {
    /// The player has not checked this version against the game on this device.
    Unverified,
    /// Checked against the current build.
    Verified,
    /// Checked against a build the game has since left.
    Stale,
    /// The player marked it as no longer working.
    Invalid,
    /// The executable cannot be read, so no conclusion is possible.
    Unknown,
}

/// Why a mark no longer applies to the current game build.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CompatibilityReason {
    /// The executable reports a different version.
    GameUpdated,
    /// The same reported version, but different file content.
    GameFileChanged,
    /// The executable could not be read.
    ExeUnreadable,
}

/// What to record when the player marks a version.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CompatibilityMark {
    Verified,
    Invalid,
}

/// The compatibility of one version on this device.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Compatibility {
    pub state: CompatibilityState,
    /// Set when the state follows from a build change or an unreadable file.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<CompatibilityReason>,
    /// When the player made the mark, kept even after the game changes.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub verified_unix_ms: Option<u64>,
    /// The game version the mark was made against.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub verified_game_version: Option<String>,
}

impl Compatibility {
    pub fn unverified() -> Self {
        Self {
            state: CompatibilityState::Unverified,
            reason: None,
            verified_unix_ms: None,
            verified_game_version: None,
        }
    }
}

/// The executable as read for this device: its reported version, a content fingerprint, or why
/// neither could be obtained. Nothing is stored until the player marks a version.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GameBuild {
    pub executable: PathBuf,
    /// The file version string; empty when the executable carries none.
    pub version: String,
    /// SHA-256 of the executable; empty when it could not be read.
    pub fingerprint: String,
    /// Why the executable could not be read.
    pub unreadable: Option<String>,
    pub checked_unix_ms: u64,
}

struct Verification {
    state: CompatibilityState,
    game_version: String,
    game_fingerprint: Option<String>,
    verified_unix_ms: u64,
}

impl Library {
    /// Read the executable now. A missing installation or an unreadable file is reported, never
    /// guessed; the result is kept only as part of a player's mark.
    pub fn game_build(&self, game: i64) -> Result<GameBuild> {
        let executable: Option<String> = self
            .0
            .query_row(
                "SELECT executable FROM installations WHERE game_id = ?1",
                [game],
                |row| row.get(0),
            )
            .optional()?;
        let checked_unix_ms = unix_ms()?;
        Ok(match executable {
            Some(path) => read_build(PathBuf::from(path), checked_unix_ms),
            None => GameBuild {
                executable: PathBuf::new(),
                version: String::new(),
                fingerprint: String::new(),
                unreadable: Some("尚未配置本机安装".into()),
                checked_unix_ms,
            },
        })
    }

    /// Read each listed game's build once, in game order.
    pub fn game_builds(&self, games: impl IntoIterator<Item = i64>) -> Result<BTreeMap<i64, GameBuild>> {
        let mut builds = BTreeMap::new();
        for game in games {
            if let std::collections::btree_map::Entry::Vacant(slot) = builds.entry(game) {
                slot.insert(self.game_build(game)?);
            }
        }
        Ok(builds)
    }

    /// The stored compatibility of a version for the game it is linked to. A mark made for another
    /// game does not carry over.
    pub fn cheat_compatibility(
        &self,
        game: i64,
        version: &str,
        build: &GameBuild,
    ) -> Result<Compatibility> {
        let verification = self
            .0
            .query_row(
                "SELECT state, game_version, game_fingerprint, verified_unix_ms
                 FROM cheat_verifications WHERE version_id = ?1 AND game_id = ?2",
                params![version, game],
                |row| {
                    let state: String = row.get(0)?;
                    Ok(Verification {
                        state: if state == "verified" {
                            CompatibilityState::Verified
                        } else {
                            CompatibilityState::Invalid
                        },
                        game_version: row.get(1)?,
                        game_fingerprint: row.get(2)?,
                        verified_unix_ms: row.get(3)?,
                    })
                },
            )
            .optional()?;
        Ok(derive(verification.as_ref(), build))
    }

    /// The game a version's resource is linked to, if any.
    pub(crate) fn version_game(&self, version: &str) -> Result<Option<i64>> {
        Ok(self
            .0
            .query_row(
                "SELECT e.game_id FROM cheat_versions v
                 JOIN cheat_resources r ON r.id = v.resource_id
                 JOIN entry_revisions e ON e.entry_id = r.entry_id
                 WHERE v.id = ?1",
                [version],
                |row| row.get(0),
            )
            .optional()?)
    }

    /// Mark a version verified or invalid for one game on this device, or clear the mark. Marking
    /// verified records the build it was checked against; it never changes the default or trust.
    pub fn set_cheat_compatibility(
        &mut self,
        game: i64,
        version: &str,
        mark: Option<CompatibilityMark>,
    ) -> Result<()> {
        ensure!(
            self.version_game(version)? == Some(game),
            "版本未关联此游戏"
        );
        let Some(mark) = mark else {
            self.0.execute(
                "DELETE FROM cheat_verifications WHERE version_id = ?1 AND game_id = ?2",
                params![version, game],
            )?;
            return Ok(());
        };
        let build = self.game_build(game)?;
        let (state, fingerprint) = match mark {
            CompatibilityMark::Verified => {
                ensure!(
                    build.unreadable.is_none() && !build.fingerprint.is_empty(),
                    "游戏文件无法读取，暂时不能标记已验证"
                );
                ("verified", Some(build.fingerprint.clone()))
            }
            // The player may know it is broken even when the executable cannot be read.
            CompatibilityMark::Invalid => (
                "invalid",
                (!build.fingerprint.is_empty()).then(|| build.fingerprint.clone()),
            ),
        };
        self.0.execute(
            "INSERT INTO cheat_verifications
                 (version_id, game_id, state, game_version, game_fingerprint, verified_unix_ms)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT(version_id, game_id) DO UPDATE SET state = excluded.state,
                 game_version = excluded.game_version,
                 game_fingerprint = excluded.game_fingerprint,
                 verified_unix_ms = excluded.verified_unix_ms",
            params![
                version,
                game,
                state,
                build.version,
                fingerprint,
                build.checked_unix_ms
            ],
        )?;
        Ok(())
    }
}

fn read_build(executable: PathBuf, checked_unix_ms: u64) -> GameBuild {
    let mut build = GameBuild {
        executable,
        version: String::new(),
        fingerprint: String::new(),
        unreadable: None,
        checked_unix_ms,
    };
    match fs::File::open(&build.executable) {
        Ok(mut file) => {
            let mut hasher = Sha256::new();
            let mut buffer = [0u8; 64 * 1024];
            loop {
                match file.read(&mut buffer) {
                    Ok(0) => break,
                    Ok(read) => hasher.update(&buffer[..read]),
                    Err(error) => {
                        build.unreadable = Some(format!("无法读取游戏文件：{error}"));
                        break;
                    }
                }
            }
            if build.unreadable.is_none() {
                build.fingerprint = hasher
                    .finalize()
                    .iter()
                    .map(|byte| format!("{byte:02x}"))
                    .collect();
                build.version =
                    super::tools::file_version(&build.executable).unwrap_or_default();
            }
        }
        Err(error) => build.unreadable = Some(format!("无法读取游戏文件：{error}")),
    }
    build
}

/// What the player sees, given their mark (if any) and the build read now. The player's own mark
/// survives a change; a build that cannot be read defeats any automatic conclusion.
fn derive(verification: Option<&Verification>, build: &GameBuild) -> Compatibility {
    let marked = |state, reason| Compatibility {
        state,
        reason,
        verified_unix_ms: verification.map(|verification| verification.verified_unix_ms),
        verified_game_version: verification.map(|verification| verification.game_version.clone()),
    };
    if verification.is_some_and(|verification| verification.state == CompatibilityState::Invalid) {
        let verification = verification.unwrap();
        let reason = build_change(verification, build)
            .or(build.unreadable.as_ref().map(|_| CompatibilityReason::ExeUnreadable));
        return marked(CompatibilityState::Invalid, reason);
    }
    if build.unreadable.is_some() {
        return marked(
            CompatibilityState::Unknown,
            Some(CompatibilityReason::ExeUnreadable),
        );
    }
    let Some(verification) = verification else {
        return Compatibility::unverified();
    };
    if verification.game_fingerprint.as_deref() == Some(build.fingerprint.as_str()) {
        return marked(CompatibilityState::Verified, None);
    }
    let reason = build_change(verification, build).or(Some(CompatibilityReason::GameFileChanged));
    marked(CompatibilityState::Stale, reason)
}

/// How the current build differs from the one the mark was made against.
fn build_change(
    verification: &Verification,
    build: &GameBuild,
) -> Option<CompatibilityReason> {
    let fingerprint = verification.game_fingerprint.as_deref()?;
    if build.unreadable.is_some() || fingerprint == build.fingerprint {
        return None;
    }
    Some(if verification.game_version == build.version {
        CompatibilityReason::GameFileChanged
    } else {
        CompatibilityReason::GameUpdated
    })
}

/// The reason a stale or invalid version cannot be opened, in the player's words. The game is
/// not started; the player can reconfirm the version or launch normally.
pub(crate) fn block_reason(compatibility: &Compatibility) -> Option<&'static str> {
    match compatibility.state {
        CompatibilityState::Stale => Some(match compatibility.reason {
            Some(CompatibilityReason::GameUpdated) => {
                "游戏已更新，待重新验证。请重新确认这个版本，或改用正常启动"
            }
            Some(CompatibilityReason::GameFileChanged) => {
                "游戏文件已变化（同版本换文件），待重新验证。请重新确认这个版本，或改用正常启动"
            }
            _ => "游戏已变化，待重新验证。请重新确认这个版本，或改用正常启动",
        }),
        CompatibilityState::Invalid => Some(match compatibility.reason {
            Some(CompatibilityReason::GameUpdated) => {
                "游戏已更新，这个版本已标记失效；请重新验证或选择其他版本，或改用正常启动"
            }
            Some(CompatibilityReason::GameFileChanged) => {
                "游戏文件已变化（同版本换文件），这个版本已标记失效；请重新验证或选择其他版本，或改用正常启动"
            }
            _ => "这个版本已标记失效，请重新验证或选择其他版本，或改用正常启动",
        }),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn build(version: &str, fingerprint: &str) -> GameBuild {
        GameBuild {
            executable: PathBuf::from("Game.exe"),
            version: version.into(),
            fingerprint: fingerprint.into(),
            unreadable: None,
            checked_unix_ms: 1,
        }
    }

    fn marked(state: CompatibilityState, version: &str, fingerprint: Option<&str>) -> Verification {
        Verification {
            state,
            game_version: version.into(),
            game_fingerprint: fingerprint.map(Into::into),
            verified_unix_ms: 42,
        }
    }

    #[test]
    fn a_newer_game_version_is_a_game_update_and_a_same_version_file_swap_is_its_own_reason() {
        let verified = marked(CompatibilityState::Verified, "1.03", Some("old"));
        let updated = derive(Some(&verified), &build("1.04", "new"));
        assert_eq!(updated.state, CompatibilityState::Stale);
        assert_eq!(updated.reason, Some(CompatibilityReason::GameUpdated));
        assert_eq!(updated.verified_unix_ms, Some(42));
        assert_eq!(updated.verified_game_version.as_deref(), Some("1.03"));

        let swapped = derive(Some(&verified), &build("1.03", "new"));
        assert_eq!(swapped.state, CompatibilityState::Stale);
        assert_eq!(swapped.reason, Some(CompatibilityReason::GameFileChanged));

        let same = derive(Some(&verified), &build("1.03", "old"));
        assert_eq!(same.state, CompatibilityState::Verified);
        assert_eq!(same.reason, None);
    }

    #[test]
    fn an_unreadable_build_is_unknown_and_beats_a_previous_verification() {
        let verified = marked(CompatibilityState::Verified, "1.03", Some("old"));
        let mut unreadable = build("", "");
        unreadable.unreadable = Some("gone".into());
        let compatibility = derive(Some(&verified), &unreadable);
        assert_eq!(compatibility.state, CompatibilityState::Unknown);
        assert_eq!(
            compatibility.reason,
            Some(CompatibilityReason::ExeUnreadable)
        );
        assert_eq!(compatibility.verified_unix_ms, Some(42));

        // Without a mark, an unreadable build is still unknown rather than "unverified".
        assert_eq!(
            derive(None, &unreadable).state,
            CompatibilityState::Unknown
        );
    }

    #[test]
    fn an_invalid_mark_survives_a_game_change_and_reports_why() {
        let invalid = marked(CompatibilityState::Invalid, "", None);
        let mut unreadable = build("", "");
        unreadable.unreadable = Some("gone".into());
        let compatibility = derive(Some(&invalid), &unreadable);
        assert_eq!(compatibility.state, CompatibilityState::Invalid);
        assert_eq!(
            compatibility.reason,
            Some(CompatibilityReason::ExeUnreadable)
        );

        let with_build = marked(CompatibilityState::Invalid, "1.03", Some("old"));
        let changed = derive(Some(&with_build), &build("1.03", "new"));
        assert_eq!(changed.state, CompatibilityState::Invalid);
        assert_eq!(changed.reason, Some(CompatibilityReason::GameFileChanged));
    }
}
