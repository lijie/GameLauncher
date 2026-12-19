#![cfg(windows)]

pub mod agent;
pub mod agent_run;
pub mod guide;
pub mod logging;
pub mod prompts;
pub mod reference;
pub mod update;
mod drive;
mod library;
mod save_archive;
mod saves;
mod session;
mod tool_session;
pub mod screenshots;

pub use drive::{DriveSync, associate_game, sync_drive};
pub use library::DirectoryEdit as WorkingDirectoryEdit;
pub use library::{
    CoverEdit, CoverImage, DirectoryEdit, DriveSettings, Game, GameDetails, GameEdit, GameOverview,
    Installation, InstallationChoice, Library, PlayStats, SaveSync, cover_content_type, data_dir,
};
pub use library::{Availability, CheatSync, Conflict, EntryDetails, GuideChange, GuideImportMode, GuideSync, LibrarySync};
pub use library::{authors, catalog, compatibility, packages, tools, trash};
pub use library::import;
pub use saves::{
    LaunchChoice, RestorePoint, RestoreSelection, SavePrompt, SaveSource, SaveStatus, SaveVersion,
    configure_save_sync, list_save_versions, save_status, snapshot_game,
};
#[doc(hidden)]
pub use session::{track, track_tool};
pub use session::{
    LaunchOutcome, LaunchReceipt, ToolBlocked, launch, launch_with_choice, launch_with_tool,
    open_tool_while_running, restore_and_launch,
};
pub use tool_session::{ToolRequest, ToolState, ToolStatus};
