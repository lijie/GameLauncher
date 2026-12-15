use anyhow::Result;
use clap::{Parser, Subcommand, ValueEnum};
use game_launcher::{
    CoverEdit, DirectoryEdit, GameEdit, Installation, InstallationChoice, LaunchChoice, Library,
    RestoreSelection, SaveSource, associate_game, configure_save_sync, data_dir,
    ToolRequest, launch_with_tool, list_save_versions, open_tool_while_running,
    restore_and_launch, save_status, snapshot_game, sync_drive, track, track_tool,
};
use std::path::PathBuf;

/// Opening tools with a game stays a test entry until stage 04 protects saves first.
const TOOL_TEST_GATE: &str = "GAME_LAUNCHER_TOOL_TEST";

/// Clap guarantees `--tool` and `--tool-version` come together.
fn tool_request(resource: String, version: String) -> Result<ToolRequest> {
    anyhow::ensure!(
        std::env::var(TOOL_TEST_GATE).as_deref() == Ok("1"),
        "使用金手指启动尚未开放，仅供测试入口使用"
    );
    Ok(ToolRequest { resource, version })
}

#[derive(Parser)]
#[command(about = "Windows 游戏启动器原型")]
struct Cli {
    #[command(subcommand)]
    command: Action,
}

#[derive(Subcommand)]
enum Action {
    /// Import UTF-8 JSON Lines from a file or stdin.
    Import {
        #[arg(long)]
        file: Option<PathBuf>,
        /// Replace populated fields with nonempty values.
        #[arg(long)]
        overwrite: bool,
        /// Simulate the whole batch on a temporary database.
        #[arg(long)]
        dry_run: bool,
        /// Emit a machine-readable report.
        #[arg(long)]
        json: bool,
    },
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
        /// Include shared IDs and local installation fields.
        #[arg(long)]
        json: bool,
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
    /// Configure and synchronize the My Drive root for this computer.
    Drive {
        #[command(subcommand)]
        command: DriveAction,
    },
    /// Manage save versions in a local sync folder.
    Saves {
        #[command(subcommand)]
        command: SavesAction,
    },
    /// Archive a game entry.
    Archive { id: i64 },
    /// Restore an archived game entry.
    Restore { id: i64 },
    /// Start a game and return once the worker confirms launch.
    Launch {
        id: i64,
        /// Continue with the current local progress for this launch.
        #[arg(long, conflicts_with_all = ["start_new", "share_local", "share_version"])]
        local: bool,
        /// Start new progress when there is no local save.
        #[arg(long, conflicts_with_all = ["share_local", "share_version"])]
        start_new: bool,
        /// Publish current local progress as the shared continuation.
        #[arg(long, conflicts_with = "share_version")]
        share_local: bool,
        /// Restore and publish a selected version as the shared continuation.
        #[arg(long)]
        share_version: Option<String>,
        /// Require the Drive heads shown by the previous launch check.
        #[arg(long, conflicts_with_all = ["local", "start_new"])]
        expect_head: Vec<String>,
        /// Test entry: cheat resource to open at its timing.
        #[arg(long, hide = true, requires = "tool_version")]
        tool: Option<String>,
        #[arg(long, hide = true, requires = "tool")]
        tool_version: Option<String>,
    },
    /// Test entry: open a tool for a game that is already running.
    #[command(hide = true)]
    OpenTool {
        id: i64,
        resource: String,
        version: String,
    },
    /// List play sessions for a game.
    Sessions { id: i64 },
    /// Show first played, last played, and total time for completed and interrupted sessions.
    Stats { id: i64 },
    #[command(hide = true)]
    Track { id: i64, receipt: PathBuf },
    #[command(hide = true)]
    TrackTool { id: i64, receipt: PathBuf },
}

#[derive(Subcommand)]
enum SavesAction {
    /// Register an older per-game sync folder for migration or manual recovery.
    Configure { id: i64, directory: PathBuf },
    /// Disable snapshots to the sync folder for this game.
    Clear { id: i64 },
    /// List Drive versions, locally saved ZIPs, or local backups.
    List {
        id: i64,
        #[arg(long)]
        backup: bool,
        #[arg(long, conflicts_with = "backup")]
        local: bool,
    },
    /// Show the status of locally saved and pending Drive versions.
    Status { id: i64 },
    /// Save a complete version from the current local saves.
    Snapshot { id: i64 },
    /// Back up local saves, restore the selected version, and launch the game.
    RestoreLaunch {
        id: i64,
        version: String,
        #[arg(long)]
        backup: bool,
        #[arg(long, conflicts_with = "backup")]
        local: bool,
    },
}

#[derive(Subcommand)]
enum DriveAction {
    /// Confirm a My Drive path, or skip setup by omitting it.
    Configure { root: Option<PathBuf> },
    /// Show the current My Drive path and any unambiguous candidate.
    Status,
    /// Exchange entries, migrate older saves, and retry pending Drive writes.
    Sync,
    /// Move local installation and play history onto a selected shared entry.
    Associate {
        source: i64,
        target: i64,
        #[arg(long)]
        installation: Option<InstallationOption>,
    },
}

#[derive(Clone, ValueEnum)]
enum InstallationOption {
    Source,
    Target,
}

fn save_source(backup: bool, local: bool) -> SaveSource {
    if local {
        SaveSource::Local
    } else if backup {
        SaveSource::Backup
    } else {
        SaveSource::Sync
    }
}

fn main() -> Result<()> {
    let directory = data_dir()?;
    let _usage = game_launcher::update::usage(&directory)?;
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
        Action::Import {
            file,
            overwrite,
            dry_run,
            json,
        } => {
            use std::io::{self, BufReader};
            let base = std::env::current_dir()?;
            let report = if let Some(path) = file {
                let path = base.join(path);
                let input = BufReader::new(std::fs::File::open(&path)?);
                game_launcher::import::run(
                    &directory,
                    input,
                    path.parent().unwrap_or(&base),
                    overwrite,
                    dry_run,
                )?
            } else {
                game_launcher::import::run(
                    &directory,
                    io::stdin().lock(),
                    &base,
                    overwrite,
                    dry_run,
                )?
            };
            if json {
                println!("{}", serde_json::to_string(&report)?);
            } else {
                report.print();
            }
            if report.has_failures() {
                anyhow::bail!("Some import rows failed");
            }
        }
        Action::List {
            json,
            archived,
            search,
            recent,
        } => {
            for warning in sync_drive(&directory)?.warnings {
                eprintln!("{warning}");
            }
            let library = Library::open(&directory)?;
            let mut games = library.browse(archived, recent)?;
            if let Some(search) = search {
                let search = search.trim().to_lowercase();
                games.retain(|game| game.title.to_lowercase().contains(&search));
            }
            if json {
                println!(
                    "{}",
                    serde_json::to_string(&library.import_inventory(&games)?)?
                );
            } else {
                println!("{}", serde_json::to_string(&games)?);
            }
        }
        Action::SyncLibrary { directory: folder } => {
            let summary = Library::open(&directory)?.sync_entries(&folder)?;
            println!("{}", serde_json::to_string(&summary)?);
        }
        Action::Drive { command } => match command {
            DriveAction::Configure { root } => {
                let library = Library::open(&directory)?;
                library.configure_drive(root)?;
                for warning in sync_drive(&directory)?.warnings {
                    eprintln!("{warning}");
                }
                println!("{}", serde_json::to_string(&library.drive_settings()?)?);
            }
            DriveAction::Status => println!(
                "{}",
                serde_json::to_string(&Library::open(&directory)?.drive_settings()?)?
            ),
            DriveAction::Sync => println!("{}", serde_json::to_string(&sync_drive(&directory)?)?),
            DriveAction::Associate {
                source,
                target,
                installation,
            } => {
                let choice = installation.map(|choice| match choice {
                    InstallationOption::Source => InstallationChoice::Source,
                    InstallationOption::Target => InstallationChoice::Target,
                });
                associate_game(&directory, source, target, choice)?;
                for warning in sync_drive(&directory)?.warnings {
                    eprintln!("{warning}");
                }
                println!("{}", serde_json::json!({ "id": target }));
            }
        },
        Action::Archive { id } | Action::Restore { id } => {
            let archived = matches!(command, Action::Archive { .. });
            Library::open(&directory)?.set_archived(id, archived)?;
            println!("{}", serde_json::json!({ "id": id, "archived": archived }));
        }
        Action::Show { id } => {
            let game = Library::open(&directory)?.entry_details(id)?;
            println!("{}", serde_json::to_string(&game)?);
        }
        Action::Saves { command } => match command {
            SavesAction::Configure {
                id,
                directory: folder,
            } => {
                configure_save_sync(&directory, id, Some(folder))?;
                println!(
                    "{}",
                    serde_json::to_string(&Library::open(&directory)?.game_details(id)?.save_sync)?
                );
            }
            SavesAction::Clear { id } => {
                configure_save_sync(&directory, id, None)?;
                println!("null");
            }
            SavesAction::List { id, backup, local } => println!(
                "{}",
                serde_json::to_string(&list_save_versions(
                    &directory,
                    id,
                    save_source(backup, local)
                )?)?
            ),
            SavesAction::Status { id } => {
                println!("{}", serde_json::to_string(&save_status(&directory, id)?)?)
            }
            SavesAction::Snapshot { id } => println!(
                "{}",
                serde_json::to_string(&snapshot_game(&directory, id)?)?
            ),
            SavesAction::RestoreLaunch {
                id,
                version,
                backup,
                local,
            } => {
                let selection = RestoreSelection {
                    source: save_source(backup, local),
                    version,
                };
                let receipt =
                    restore_and_launch(&std::env::current_exe()?, &directory, id, &selection)?;
                println!("{}", serde_json::to_string(&receipt)?);
            }
        },
        Action::Launch {
            id,
            local,
            start_new,
            share_local,
            share_version,
            expect_head,
            tool,
            tool_version,
        } => {
            let tool = match tool.zip(tool_version) {
                Some((resource, version)) => Some(tool_request(resource, version)?),
                None => None,
            };
            anyhow::ensure!(
                expect_head.is_empty() || share_local || share_version.is_some(),
                "--expect-head 需要与 --share-local 或 --share-version 一起使用"
            );
            let seen_heads = (!expect_head.is_empty()).then_some(expect_head);
            let choice = if local {
                LaunchChoice::ContinueLocal
            } else if start_new {
                LaunchChoice::StartNew
            } else if share_local {
                LaunchChoice::ShareLocal { seen_heads }
            } else if let Some(version) = share_version {
                LaunchChoice::ShareVersion {
                    version,
                    seen_heads,
                }
            } else {
                LaunchChoice::Automatic
            };
            let receipt =
                launch_with_tool(&std::env::current_exe()?, &directory, id, &choice, tool.as_ref())?
                    .into_receipt()?;
            if let Some(notice) = &receipt.save_notice {
                eprintln!("{notice}");
            }
            if let Some(notice) = receipt
                .restore_point
                .as_ref()
                .and_then(game_launcher::RestorePoint::notice)
            {
                eprintln!("{notice}");
            }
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
        Action::OpenTool {
            id,
            resource,
            version,
        } => {
            let tool = tool_request(resource, version)?;
            let status = open_tool_while_running(&std::env::current_exe()?, &directory, id, &tool)?;
            println!("{}", serde_json::to_string(&status)?);
            if status.state == game_launcher::ToolState::Failed {
                anyhow::bail!("{}", status.message.as_deref().unwrap_or("工具未能打开"));
            }
        }
        Action::Track { id, receipt } => track(&std::env::current_dir()?, id, &receipt)?,
        Action::TrackTool { id, receipt } => track_tool(&std::env::current_dir()?, id, &receipt)?,
    }
    Ok(())
}
