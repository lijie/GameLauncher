//! DTOs exposed to TSX. Field names keep the core's snake_case JSON shape so
//! the TS logic ported from `ui/` keeps working.

use game_launcher as gl;
use nsh_core::prelude::*;
use std::path::PathBuf;

#[derive(JsObject)]
pub struct Game {
    pub id: i64,
    pub title: String,
    #[prop(rename = "has_cover")]
    pub has_cover: bool,
    pub installed: bool,
}

impl From<gl::Game> for Game {
    fn from(game: gl::Game) -> Self {
        Self {
            id: game.id,
            title: game.title,
            has_cover: game.has_cover,
            installed: game.installed,
        }
    }
}

#[derive(JsObject)]
pub struct GameList {
    pub entries: Vec<Game>,
    #[prop(rename = "measure_startup")]
    pub measure_startup: bool,
}

#[derive(serde::Serialize, JsObject)]
pub struct GameOverview {
    pub id: i64,
    pub title: String,
    #[prop(rename = "has_cover")]
    pub has_cover: bool,
    pub installed: bool,
    #[prop(rename = "added_unix_ms")]
    pub added_unix_ms: Option<u64>,
    #[prop(rename = "has_cheats")]
    pub has_cheats: bool,
    pub liked: bool,
    #[prop(rename = "guide_kind", skip_none)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub guide_kind: Option<String>,
    #[prop(rename = "guide_total_nodes", skip_none)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub guide_total_nodes: Option<u32>,
    #[prop(rename = "guide_completed_nodes", skip_none)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub guide_completed_nodes: Option<u32>,
}

impl From<gl::GameOverview> for GameOverview {
    fn from(entry: gl::GameOverview) -> Self {
        Self {
            id: entry.game.id,
            title: entry.game.title,
            has_cover: entry.game.has_cover,
            installed: entry.game.installed,
            added_unix_ms: entry.added_unix_ms,
            has_cheats: entry.has_cheats,
            liked: entry.liked,
            guide_kind: entry.guide_kind,
            guide_total_nodes: entry.guide_total_nodes,
            guide_completed_nodes: entry.guide_completed_nodes,
        }
    }
}

#[derive(JsObject)]
pub struct GameOverviewList {
    pub entries: Vec<GameOverview>,
    #[prop(rename = "measure_startup")]
    pub measure_startup: bool,
}

#[derive(JsObject)]
pub struct Installation {
    pub executable: String,
    pub args: Vec<String>,
    #[prop(rename = "working_directory")]
    pub working_directory: Option<String>,
    #[prop(rename = "save_directory")]
    pub save_directory: Option<String>,
}

impl Installation {
    pub fn into_core(self) -> gl::Installation {
        gl::Installation {
            executable: PathBuf::from(self.executable),
            args: self.args,
            working_directory: self.working_directory.map(PathBuf::from),
            save_directory: self.save_directory.map(PathBuf::from),
        }
    }
}

impl From<gl::Installation> for Installation {
    fn from(installation: gl::Installation) -> Self {
        Self {
            executable: installation.executable.display().to_string(),
            args: installation.args,
            working_directory: installation
                .working_directory
                .map(|path| path.display().to_string()),
            save_directory: installation.save_directory.map(|path| path.display().to_string()),
        }
    }
}

#[derive(JsObject)]
pub struct SaveSync {
    pub directory: String,
    #[prop(rename = "last_snapshot_error")]
    pub last_snapshot_error: Option<String>,
}

impl From<gl::SaveSync> for SaveSync {
    fn from(sync: gl::SaveSync) -> Self {
        Self {
            directory: sync.directory.display().to_string(),
            last_snapshot_error: sync.last_snapshot_error,
        }
    }
}

#[derive(JsObject)]
pub struct EntryDetails {
    pub title: String,
    #[prop(rename = "has_cover")]
    pub has_cover: bool,
    pub installation: Option<Installation>,
    #[prop(rename = "save_sync", skip_none)]
    pub save_sync: Option<SaveSync>,
}

impl From<gl::EntryDetails> for EntryDetails {
    fn from(details: gl::EntryDetails) -> Self {
        match details {
            gl::EntryDetails::Installed(game) => Self {
                title: game.title,
                has_cover: game.has_cover,
                installation: Some(game.installation.into()),
                save_sync: game.save_sync.map(Into::into),
            },
            gl::EntryDetails::Uninstalled {
                title, has_cover, ..
            } => Self {
                title,
                has_cover,
                installation: None,
                save_sync: None,
            },
        }
    }
}

#[derive(JsObject)]
#[prop(tag = "kind")]
pub enum DirectoryEdit {
    #[prop(rename = "set")]
    Set { path: String },
    #[prop(rename = "clear")]
    Clear,
}

impl DirectoryEdit {
    fn into_core(self) -> gl::DirectoryEdit {
        match self {
            Self::Set { path } => gl::DirectoryEdit::Set(PathBuf::from(path)),
            Self::Clear => gl::DirectoryEdit::Clear,
        }
    }
}

#[derive(JsObject)]
#[prop(tag = "kind")]
pub enum CoverEdit {
    #[prop(rename = "set")]
    Set { path: String },
    #[prop(rename = "clear")]
    Clear,
}

impl CoverEdit {
    fn into_core(self) -> gl::CoverEdit {
        match self {
            Self::Set { path } => gl::CoverEdit::Set(PathBuf::from(path)),
            Self::Clear => gl::CoverEdit::Clear,
        }
    }
}

#[derive(JsObject)]
pub struct GameEdit {
    pub title: Option<String>,
    pub executable: Option<String>,
    pub args: Option<Vec<String>>,
    #[prop(rename = "working_directory")]
    pub working_directory: Option<DirectoryEdit>,
    #[prop(rename = "save_directory")]
    pub save_directory: Option<DirectoryEdit>,
    pub cover: Option<CoverEdit>,
}

impl GameEdit {
    pub fn into_core(self) -> gl::GameEdit {
        gl::GameEdit {
            title: self.title,
            executable: self.executable.map(PathBuf::from),
            args: self.args,
            working_directory: self.working_directory.map(DirectoryEdit::into_core),
            save_directory: self.save_directory.map(DirectoryEdit::into_core),
            cover: self.cover.map(CoverEdit::into_core),
        }
    }
}

#[derive(JsObject)]
#[prop(tag = "status")]
pub enum GameSave {
    #[prop(rename = "saved")]
    Saved {
        game: Game,
        #[prop(rename = "cover_warning")]
        cover_warning: bool,
    },
    #[prop(rename = "cover_download_failed")]
    CoverDownloadFailed { message: String },
}

#[derive(JsObject)]
pub struct PlayStats {
    #[prop(rename = "first_played_unix_ms")]
    pub first_played_unix_ms: Option<u64>,
    #[prop(rename = "last_played_unix_ms")]
    pub last_played_unix_ms: Option<u64>,
    #[prop(rename = "total_played_ms")]
    pub total_played_ms: u64,
}

impl From<gl::PlayStats> for PlayStats {
    fn from(stats: gl::PlayStats) -> Self {
        Self {
            first_played_unix_ms: stats.first_played_unix_ms,
            last_played_unix_ms: stats.last_played_unix_ms,
            total_played_ms: stats.total_played_ms,
        }
    }
}

#[derive(JsObject)]
pub struct SaveVersion {
    pub id: String,
    pub device: String,
    #[prop(rename = "created_unix_ms")]
    pub created_unix_ms: u64,
}

impl From<gl::SaveVersion> for SaveVersion {
    fn from(version: gl::SaveVersion) -> Self {
        Self {
            id: version.id,
            device: version.device,
            created_unix_ms: version.created_unix_ms,
        }
    }
}

#[derive(PropEnum)]
pub enum SaveSource {
    #[prop(rename = "sync")]
    Sync,
    #[prop(rename = "backup")]
    Backup,
    #[prop(rename = "local")]
    Local,
}

impl SaveSource {
    pub fn into_core(self) -> gl::SaveSource {
        match self {
            Self::Sync => gl::SaveSource::Sync,
            Self::Backup => gl::SaveSource::Backup,
            Self::Local => gl::SaveSource::Local,
        }
    }
}

#[derive(JsObject)]
#[prop(tag = "status")]
pub enum RestorePoint {
    #[prop(rename = "created")]
    Created {
        version: SaveVersion,
        shared: bool,
        #[prop(skip_none)]
        notice: Option<String>,
    },
    #[prop(rename = "unconfigured")]
    Unconfigured { notice: String },
    #[prop(rename = "no_local_save")]
    NoLocalSave { notice: String },
}

impl From<gl::RestorePoint> for RestorePoint {
    fn from(point: gl::RestorePoint) -> Self {
        match point {
            gl::RestorePoint::Created {
                version,
                shared,
                notice,
            } => Self::Created {
                version: version.into(),
                shared,
                notice,
            },
            gl::RestorePoint::Unconfigured { notice } => Self::Unconfigured { notice },
            gl::RestorePoint::NoLocalSave { notice } => Self::NoLocalSave { notice },
        }
    }
}

#[derive(PropEnum)]
pub enum ToolState {
    #[prop(rename = "opened")]
    Opened,
    #[prop(rename = "failed")]
    Failed,
    #[prop(rename = "scheduled")]
    Scheduled,
    #[prop(rename = "manual")]
    Manual,
}

impl From<gl::ToolState> for ToolState {
    fn from(state: gl::ToolState) -> Self {
        match state {
            gl::ToolState::Opened => Self::Opened,
            gl::ToolState::Failed => Self::Failed,
            gl::ToolState::Scheduled => Self::Scheduled,
            gl::ToolState::Manual => Self::Manual,
        }
    }
}

#[derive(JsObject)]
pub struct ToolStatus {
    pub resource: String,
    pub version: String,
    pub name: String,
    /// The tool's timing as the core serializes it (`{ mode: "after_game" }`, ...).
    pub timing: serde_json::Value,
    pub state: ToolState,
    pub pid: Option<u32>,
    pub message: Option<String>,
}

impl From<gl::ToolStatus> for ToolStatus {
    fn from(tool: gl::ToolStatus) -> Self {
        Self {
            resource: tool.resource,
            version: tool.version,
            name: tool.name,
            timing: serde_json::to_value(tool.timing).unwrap_or(serde_json::Value::Null),
            state: tool.state.into(),
            pid: tool.pid,
            message: tool.message,
        }
    }
}

#[derive(JsObject)]
#[prop(tag = "kind")]
pub enum LaunchChoice {
    #[prop(rename = "automatic")]
    Automatic,
    #[prop(rename = "continue_local")]
    ContinueLocal,
    #[prop(rename = "start_new")]
    StartNew,
    #[prop(rename = "share_local")]
    ShareLocal {
        #[prop(rename = "seen_heads")]
        seen_heads: Option<Vec<String>>,
    },
    #[prop(rename = "share_version")]
    ShareVersion {
        version: String,
        #[prop(rename = "seen_heads")]
        seen_heads: Option<Vec<String>>,
    },
    #[prop(rename = "restore")]
    Restore { source: SaveSource, version: String },
}

impl LaunchChoice {
    pub fn into_core(self) -> gl::LaunchChoice {
        match self {
            Self::Automatic => gl::LaunchChoice::Automatic,
            Self::ContinueLocal => gl::LaunchChoice::ContinueLocal,
            Self::StartNew => gl::LaunchChoice::StartNew,
            Self::ShareLocal { seen_heads } => gl::LaunchChoice::ShareLocal { seen_heads },
            Self::ShareVersion {
                version,
                seen_heads,
            } => gl::LaunchChoice::ShareVersion {
                version,
                seen_heads,
            },
            Self::Restore { source, version } => gl::LaunchChoice::Restore(gl::RestoreSelection {
                source: source.into_core(),
                version,
            }),
        }
    }
}

#[derive(JsObject)]
pub struct ToolRequest {
    pub resource: String,
    pub version: String,
}

impl ToolRequest {
    pub fn into_core(self) -> gl::ToolRequest {
        gl::ToolRequest {
            resource: self.resource,
            version: self.version,
        }
    }
}

#[derive(JsObject)]
#[prop(tag = "status")]
pub enum LaunchOutcome {
    #[prop(rename = "launched")]
    Launched {
        #[prop(rename = "session_id")]
        session_id: i64,
        #[prop(rename = "game_pid")]
        game_pid: u32,
        #[prop(rename = "worker_pid")]
        worker_pid: u32,
        #[prop(rename = "save_notice", skip_none)]
        save_notice: Option<String>,
        #[prop(rename = "restore_point", skip_none)]
        restore_point: Option<RestorePoint>,
        tools: Vec<ToolStatus>,
    },
    #[prop(rename = "needs_choice")]
    NeedsChoice {
        message: String,
        #[prop(rename = "local_save")]
        local_save: bool,
        #[prop(rename = "can_share")]
        can_share: bool,
        versions: Vec<SaveVersion>,
        heads: Vec<String>,
    },
    #[prop(rename = "tool_blocked")]
    ToolBlocked { message: String },
}

impl From<gl::LaunchOutcome> for LaunchOutcome {
    fn from(outcome: gl::LaunchOutcome) -> Self {
        match outcome {
            gl::LaunchOutcome::Launched(receipt) => Self::Launched {
                session_id: receipt.session_id,
                game_pid: receipt.game_pid,
                worker_pid: receipt.worker_pid,
                save_notice: receipt.save_notice,
                restore_point: receipt.restore_point.map(Into::into),
                tools: receipt.tools.into_iter().map(Into::into).collect(),
            },
            gl::LaunchOutcome::NeedsChoice(prompt) => Self::NeedsChoice {
                message: prompt.message,
                local_save: prompt.local_save,
                can_share: prompt.can_share,
                versions: prompt.versions.into_iter().map(Into::into).collect(),
                heads: prompt.heads,
            },
            gl::LaunchOutcome::ToolBlocked(blocked) => Self::ToolBlocked {
                message: blocked.message,
            },
        }
    }
}

/// A global toggle key: a Windows virtual-key code and its modifiers.
#[derive(serde::Deserialize, JsObject)]
pub struct ReferenceShortcut {
    pub key: u16,
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
}

impl ReferenceShortcut {
    pub fn into_core(self) -> Result<gl::reference::Shortcut, String> {
        let key = u8::try_from(self.key).map_err(|_| format!("无效的按键代码：{}", self.key))?;
        Ok(gl::reference::Shortcut {
            key,
            ctrl: self.ctrl,
            alt: self.alt,
            shift: self.shift,
        })
    }
}

#[derive(serde::Deserialize, serde::Serialize, JsObject)]
pub struct ScreenshotSettings {
    pub enabled: bool,
    pub key: u16,
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub root: String,
    pub sound: bool,
}

impl ScreenshotSettings {
    pub fn from_core(settings: &gl::screenshots::Settings) -> Result<Self, String> {
        let value = serde_json::to_value(settings).map_err(|error| error.to_string())?;
        serde_json::from_value(value).map_err(|error| error.to_string())
    }

    pub fn into_core(self) -> Result<gl::screenshots::Settings, String> {
        let value = serde_json::to_value(self).map_err(|error| error.to_string())?;
        serde_json::from_value(value).map_err(|error| error.to_string())
    }
}

#[derive(JsObject)]
pub struct DriveSettings {
    pub root: Option<String>,
    pub confirmed: bool,
    pub candidate: Option<String>,
}

impl From<gl::DriveSettings> for DriveSettings {
    fn from(settings: gl::DriveSettings) -> Self {
        Self {
            root: settings.root.map(|path| path.display().to_string()),
            confirmed: settings.confirmed,
            candidate: settings.candidate.map(|path| path.display().to_string()),
        }
    }
}

/// Sync warnings; the library and cheat summaries are not shown by the UI.
#[derive(JsObject)]
pub struct DriveSync {
    pub warnings: Vec<String>,
}

impl From<gl::DriveSync> for DriveSync {
    fn from(sync: gl::DriveSync) -> Self {
        Self {
            warnings: sync.warnings,
        }
    }
}

#[derive(PropEnum)]
pub enum InstallationChoice {
    #[prop(rename = "source")]
    Source,
    #[prop(rename = "target")]
    Target,
}

impl InstallationChoice {
    pub fn into_core(self) -> gl::InstallationChoice {
        match self {
            Self::Source => gl::InstallationChoice::Source,
            Self::Target => gl::InstallationChoice::Target,
        }
    }
}

#[derive(JsObject)]
pub struct SaveStatus {
    pub directory: Option<String>,
    #[prop(rename = "local_directory")]
    pub local_directory: Option<String>,
    #[prop(rename = "drive_configured")]
    pub drive_configured: bool,
    #[prop(rename = "legacy_folder_id")]
    pub legacy_folder_id: Option<String>,
    #[prop(rename = "latest_local")]
    pub latest_local: Option<SaveVersion>,
    pub pending: usize,
    #[prop(rename = "local_error")]
    pub local_error: Option<String>,
    #[prop(rename = "drive_error")]
    pub drive_error: Option<String>,
}

impl From<gl::SaveStatus> for SaveStatus {
    fn from(status: gl::SaveStatus) -> Self {
        Self {
            directory: status.directory.map(|path| path.display().to_string()),
            local_directory: status
                .local_directory
                .map(|path| path.display().to_string()),
            drive_configured: status.drive_configured,
            legacy_folder_id: status.legacy_folder_id,
            latest_local: status.latest_local.map(Into::into),
            pending: status.pending,
            local_error: status.local_error,
            drive_error: status.drive_error,
        }
    }
}

#[derive(JsObject)]
pub struct RestoreSelection {
    pub source: SaveSource,
    pub version: String,
}

impl RestoreSelection {
    pub fn into_core(self) -> gl::RestoreSelection {
        gl::RestoreSelection {
            source: self.source.into_core(),
            version: self.version,
        }
    }
}

/// Which path a file dialog picks (`Desktop.choose_path`).
#[derive(PropEnum)]
pub enum PathKind {
    #[prop(rename = "screenshots")]
    Screenshots,
    #[prop(rename = "executable")]
    Executable,
    #[prop(rename = "working_directory")]
    WorkingDirectory,
    #[prop(rename = "drive_root")]
    DriveRoot,
    #[prop(rename = "legacy_save_directory")]
    LegacySaveDirectory,
    #[prop(rename = "save_directory")]
    SaveDirectory,
    #[prop(rename = "cover")]
    Cover,
    #[prop(rename = "cheat_file")]
    CheatFile,
    #[prop(rename = "cheat_folder")]
    CheatFolder,
    #[prop(rename = "cheat_engine")]
    CheatEngine,
    #[prop(rename = "cheat_export")]
    CheatExport,
    #[prop(rename = "cheat_migration")]
    CheatMigration,
    #[prop(rename = "guide_file")]
    GuideFile,
}

/// A SteamGridDB game match returned by title search.
#[derive(serde::Deserialize, JsObject)]
pub struct GameMatch {
    pub id: u32,
    pub name: String,
    #[prop(rename = "release_date")]
    pub release_date: Option<i64>,
}

/// A SteamGridDB portrait cover candidate.
#[derive(JsObject)]
pub struct Grid {
    pub id: u32,
    pub url: String,
    pub thumb: String,
    pub width: u32,
    pub height: u32,
    pub score: i32,
}

/// An online cover picked in the form. `automatic` marks a recommendation the
/// player did not review, so a failed download only warns instead of failing the save.
#[derive(JsObject)]
pub struct OnlineCover {
    pub url: String,
    pub automatic: bool,
}

/// The current log level and the folder holding the launcher's log files.
#[derive(JsObject)]
pub struct LogSettings {
    pub level: String,
    pub folder: String,
}

/// What `Desktop.updateStart` reports at launch: the version, whether updates are
/// enabled in this build, and the previous install attempt (`""`, `"updated"` or `"failed"`).
#[derive(JsObject)]
pub struct UpdateStart {
    pub version: String,
    pub enabled: bool,
    pub result: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn game_overview_serializes_guide_fields_when_some_and_omits_when_none() {
        let none_dto: GameOverview = gl::GameOverview {
            game: gl::Game {
                id: 1,
                title: "No Guide".into(),
                has_cover: false,
                installed: true,
            },
            added_unix_ms: Some(10),
            has_cheats: false,
            liked: false,
            guide_kind: None,
            guide_total_nodes: None,
            guide_completed_nodes: None,
        }
        .into();
        let none_val = serde_json::to_value(&none_dto).unwrap();
        let none_obj = none_val.as_object().unwrap();
        assert_eq!(none_val["has_cheats"], false);
        assert_eq!(none_val["liked"], false);
        assert!(!none_obj.contains_key("guide_kind"));
        assert!(!none_obj.contains_key("guide_total_nodes"));
        assert!(!none_obj.contains_key("guide_completed_nodes"));

        let wt_dto: GameOverview = gl::GameOverview {
            game: gl::Game {
                id: 2,
                title: "Walkthrough".into(),
                has_cover: true,
                installed: true,
            },
            added_unix_ms: Some(20),
            has_cheats: true,
            liked: true,
            guide_kind: Some("walkthrough".into()),
            guide_total_nodes: Some(10),
            guide_completed_nodes: Some(4),
        }
        .into();
        let wt_val = serde_json::to_value(&wt_dto).unwrap();
        assert_eq!(wt_val["has_cheats"], true);
        assert_eq!(wt_val["liked"], true);
        assert_eq!(wt_val["guide_kind"], "walkthrough");
        assert_eq!(wt_val["guide_total_nodes"], 10);
        assert_eq!(wt_val["guide_completed_nodes"], 4);

        let ref_dto: GameOverview = gl::GameOverview {
            game: gl::Game {
                id: 3,
                title: "Reference".into(),
                has_cover: false,
                installed: false,
            },
            added_unix_ms: None,
            has_cheats: false,
            liked: false,
            guide_kind: Some("reference".into()),
            guide_total_nodes: None,
            guide_completed_nodes: None,
        }
        .into();
        let ref_val = serde_json::to_value(&ref_dto).unwrap();
        let ref_obj = ref_val.as_object().unwrap();
        assert_eq!(ref_val["has_cheats"], false);
        assert_eq!(ref_val["liked"], false);
        assert_eq!(ref_obj.get("guide_kind").and_then(|v| v.as_str()), Some("reference"));
        assert!(!ref_obj.contains_key("guide_total_nodes"));
        assert!(!ref_obj.contains_key("guide_completed_nodes"));
    }
}
