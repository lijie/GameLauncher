#![cfg(windows)]

mod drive;
mod library;
mod session;

pub use drive::{
    DriveFolder, authorize_drive, create_save_folder, link_save_folder, list_save_folders,
};
pub use library::DirectoryEdit as WorkingDirectoryEdit;
pub use library::{
    CoverEdit, DirectoryEdit, DriveSync, Game, GameDetails, GameEdit, Installation, Library,
    PlayStats, cover_content_type, data_dir,
};
pub use library::{EntryDetails, LibrarySync};
#[doc(hidden)]
pub use session::track;
pub use session::{LaunchReceipt, launch};
