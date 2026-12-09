#![cfg(windows)]

mod library;
mod session;

pub use library::{Game, Installation, Library, data_dir};
#[doc(hidden)]
pub use session::track;
pub use session::{LaunchReceipt, launch};
