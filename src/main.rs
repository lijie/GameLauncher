use anyhow::Result;
use clap::{Parser, Subcommand};
use game_launcher::{
    CoverEdit, DirectoryEdit, GameEdit, Installation, Library, authorize_drive, create_save_folder,
    data_dir, launch, link_save_folder, list_save_folders, track,
};
use std::path::PathBuf;

#[derive(Parser)]
#[command(about = "Windows 游戏启动器原型")]
struct Cli {
    #[command(subcommand)]
    command: Action,
}

#[derive(Subcommand)]
enum Action {
    /// Add a game and its local installation.
    Add {
        title: String,
        /// Path to the game's .exe file.
        executable: PathBuf,
        /// Local JPEG or PNG cover.
        #[arg(long)]
        cover: Option<PathBuf>,
        /// One launch argument. Repeat for additional arguments.
        #[arg(long = "arg", allow_hyphen_values = true)]
        args: Vec<String>,
        /// Working directory for the game process.
        #[arg(long)]
        cwd: Option<PathBuf>,
        /// Local folder where the game stores saves.
        #[arg(long)]
        save_dir: Option<PathBuf>,
    },
    /// Edit a game and its local installation. Omitted fields keep their current values.
    Edit {
        id: i64,
        #[arg(long)]
        title: Option<String>,
        /// New path to the game's .exe file.
        #[arg(long)]
        exe: Option<PathBuf>,
        /// One launch argument. Repeat to replace the complete argument list.
        #[arg(long = "arg", allow_hyphen_values = true)]
        args: Vec<String>,
        #[arg(long, conflicts_with = "args")]
        clear_args: bool,
        #[arg(long)]
        cwd: Option<PathBuf>,
        #[arg(long, conflicts_with = "cwd")]
        clear_cwd: bool,
        /// Local folder where the game stores saves.
        #[arg(long)]
        save_dir: Option<PathBuf>,
        /// Remove the configured local save directory.
        #[arg(long, conflicts_with = "save_dir")]
        clear_save_dir: bool,
        /// Replace the cover with a local JPEG or PNG file.
        #[arg(long)]
        cover: Option<PathBuf>,
        #[arg(long, conflicts_with = "cover")]
        clear_cover: bool,
    },
    /// List entries in the game library.
    List {
        /// Show archived entries.
        #[arg(long)]
        archived: bool,
        /// Find titles containing this text, ignoring case.
        #[arg(long)]
        search: Option<String>,
        /// Put recently played games first, using recorded sessions.
        #[arg(long)]
        recent: bool,
    },
    /// Show a game entry and its local installation, if configured.
    Show { id: i64 },
    /// Exchange game entries through a shared Drive desktop folder.
    SyncLibrary { directory: PathBuf },
    /// Configure Google Drive save folders.
    Drive {
        #[command(subcommand)]
        command: DriveAction,
    },
    /// Archive a game entry.
    Archive { id: i64 },
    /// Restore an archived game entry.
    Restore { id: i64 },
    /// Start a game and return once the worker confirms launch.
    Launch { id: i64 },
    /// List play sessions for a game.
    Sessions { id: i64 },
    /// Show first played, last played, and total time for completed and interrupted sessions.
    Stats { id: i64 },
    #[command(hide = true)]
    Track { id: i64, receipt: PathBuf },
}

#[derive(Subcommand)]
enum DriveAction {
    /// Sign in to Google Drive in the system browser.
    Auth,
    /// List cloud save folders and their IDs.
    List,
    /// Enable Drive sync locally. Works offline.
    Enable { id: i64 },
    /// Create a cloud save folder for a game.
    Create { id: i64 },
    /// Link an existing cloud save folder by its Drive ID.
    Link { id: i64, folder_id: String },
}

fn main() -> Result<()> {
    let directory = data_dir()?;
    let command = Cli::parse().command;
    match command {
        Action::Add {
            title,
            executable,
            cover,
            args,
            cwd,
            save_dir,
        } => {
            let installation = Installation {
                executable,
                args,
                working_directory: cwd,
                save_directory: save_dir,
            };
            let game = Library::open(&directory)?.add(title, installation, cover.as_deref())?;
            println!("{}", serde_json::to_string(&game)?);
        }
        Action::Edit {
            id,
            title,
            exe,
            args,
            clear_args,
            cwd,
            clear_cwd,
            save_dir,
            clear_save_dir,
            cover,
            clear_cover,
        } => {
            let edit = GameEdit {
                title,
                executable: exe,
                args: (clear_args || !args.is_empty()).then_some(args),
                working_directory: if clear_cwd {
                    Some(DirectoryEdit::Clear)
                } else {
                    cwd.map(DirectoryEdit::Set)
                },
                save_directory: if clear_save_dir {
                    Some(DirectoryEdit::Clear)
                } else {
                    save_dir.map(DirectoryEdit::Set)
                },
                cover: if clear_cover {
                    Some(CoverEdit::Clear)
                } else {
                    cover.map(CoverEdit::Set)
                },
            };
            let game = Library::open(&directory)?.edit(id, edit)?;
            println!("{}", serde_json::to_string(&game)?);
        }
        Action::List {
            archived,
            search,
            recent,
        } => {
            let library = Library::open(&directory)?;
            let mut games = library.browse(archived, recent)?;
            if let Some(search) = search {
                let search = search.trim().to_lowercase();
                games.retain(|game| game.title.to_lowercase().contains(&search));
            }
            println!("{}", serde_json::to_string(&games)?);
        }
        Action::SyncLibrary { directory: folder } => {
            let summary = Library::open(&directory)?.sync_entries(&folder)?;
            println!("{}", serde_json::to_string(&summary)?);
        }
        Action::Archive { id } | Action::Restore { id } => {
            let archived = matches!(command, Action::Archive { .. });
            Library::open(&directory)?.set_archived(id, archived)?;
            println!("{}", serde_json::json!({ "id": id, "archived": archived }));
        }
        Action::Show { id } => {
            let game = Library::open(&directory)?.entry_details(id)?;
            println!("{}", serde_json::to_string(&game)?);
        }
        Action::Drive { command } => match command {
            DriveAction::Auth => {
                authorize_drive(&directory)?;
                println!("{}", serde_json::json!({ "authorized": true }));
            }
            DriveAction::List => println!(
                "{}",
                serde_json::to_string(&list_save_folders(&directory)?)?
            ),
            DriveAction::Enable { id } => {
                let sync = Library::open(&directory)?.enable_drive_sync(id)?;
                println!("{}", serde_json::to_string(&sync)?);
            }
            DriveAction::Create { id } => println!(
                "{}",
                serde_json::to_string(&create_save_folder(&directory, id)?)?
            ),
            DriveAction::Link { id, folder_id } => println!(
                "{}",
                serde_json::to_string(&link_save_folder(&directory, id, &folder_id)?)?
            ),
        },
        Action::Launch { id } => {
            let receipt = launch(&std::env::current_exe()?, &directory, id)?;
            println!("{}", serde_json::to_string(&receipt)?);
        }
        Action::Sessions { id } => {
            println!(
                "{}",
                serde_json::to_string(&Library::open(&directory)?.sessions(id)?)?
            );
        }
        Action::Stats { id } => {
            println!(
                "{}",
                serde_json::to_string(&Library::open(&directory)?.play_stats(id)?)?
            );
        }
        Action::Track { id, receipt } => track(&std::env::current_dir()?, id, &receipt)?,
    }
    Ok(())
}
