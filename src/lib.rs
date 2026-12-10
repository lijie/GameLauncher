#![cfg(windows)]

mod library;
mod session;

pub use library::{
    CoverEdit, Game, GameDetails, GameEdit, Installation, Library, PlayStats, WorkingDirectoryEdit,
    cover_content_type, data_dir,
};
#[doc(hidden)]
pub use session::track;
pub use session::{LaunchReceipt, launch};
