#![cfg(windows)]

mod library;
mod session;

pub use library::{
    Game, GameDetails, GameEdit, Installation, Library, PlayStats, WorkingDirectoryEdit, data_dir,
};
#[doc(hidden)]
pub use session::track;
pub use session::{LaunchReceipt, launch};
