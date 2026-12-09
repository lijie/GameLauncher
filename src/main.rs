use anyhow::Result;
use clap::{Parser, Subcommand};
use game_launcher::{Installation, Library, data_dir, launch, track};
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
        #[arg(long)]
        cover: Option<PathBuf>,
        /// One launch argument. Repeat for additional arguments.
        #[arg(long = "arg", allow_hyphen_values = true)]
        args: Vec<String>,
        /// Working directory for the game process.
        #[arg(long)]
        cwd: Option<PathBuf>,
    },
    /// List the game library.
    List,
    /// Start a game and return once the worker confirms launch.
    Launch { id: i64 },
    /// List play sessions for a game.
    Sessions { id: i64 },
    /// Show first played, last played, and total time for completed and interrupted sessions.
    Stats { id: i64 },
    #[command(hide = true)]
    Track { id: i64, receipt: PathBuf },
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
        } => {
            let installation = Installation {
                executable,
                args,
                working_directory: cwd,
            };
            let game = Library::open(&directory)?.add(title, installation, cover.as_deref())?;
            println!("{}", serde_json::to_string(&game)?);
        }
        Action::List => println!(
            "{}",
            serde_json::to_string(&Library::open(&directory)?.games()?)?
        ),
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
