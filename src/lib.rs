#![cfg(windows)]

pub mod update;
mod drive;
mod library;
mod save_archive;
mod saves;
mod session;
pub mod screenshots;

pub use drive::{DriveSync, associate_game, sync_drive};
pub use library::DirectoryEdit as WorkingDirectoryEdit;
pub use library::{
    CoverEdit, CoverImage, DirectoryEdit, DriveSettings, Game, GameDetails, GameEdit, GameOverview,
    Installation, InstallationChoice, Library, PlayStats, SaveSync, cover_content_type, data_dir,
};
pub use library::{EntryDetails, LibrarySync};
pub use library::{catalog, packages, tools};
pub use library::import;
pub use saves::{
    LaunchChoice, RestoreSelection, SavePrompt, SaveSource, SaveStatus, SaveVersion,
    configure_save_sync, list_save_versions, save_status, snapshot_game,
};
#[doc(hidden)]
pub use session::track;
pub use session::{LaunchOutcome, LaunchReceipt, launch, launch_with_choice, restore_and_launch};
