#![cfg(windows)]

mod library;
mod session;

pub use library::DirectoryEdit as WorkingDirectoryEdit;
pub use library::{
    CoverEdit, DirectoryEdit, Game, GameDetails, GameEdit, Installation, Library, PlayStats,
    cover_content_type, data_dir,
};
#[doc(hidden)]
pub use session::track;
pub use session::{LaunchReceipt, launch};
