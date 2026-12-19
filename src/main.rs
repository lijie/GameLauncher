use anyhow::{Context, Result};
use clap::{Parser, Subcommand, ValueEnum};
use game_launcher::guide::{
    GuideError, GuideKind, MAX_FILE_BYTES, validate_json,
};
use game_launcher::{
    CoverEdit, DirectoryEdit, GameEdit, GuideImportMode, Installation, InstallationChoice,
    LaunchChoice, Library, RestoreSelection, SaveSource, ToolRequest, associate_game,
    configure_save_sync, data_dir, launch_with_tool, list_save_versions, open_tool_while_running,
    restore_and_launch, save_status, snapshot_game, sync_drive, track, track_tool,
};
use game_launcher::agent;
use game_launcher::agent_run::DEFAULT_TIMEOUT;
use game_launcher::packages::migration::ExportScope;
use std::path::PathBuf;
use std::process::ExitCode;

#[derive(Parser)]
#[command(about = "Windows 游戏启动器原型")]
struct Cli {
    /// Write records to this log file. The launcher passes one to the workers it starts.
    #[arg(long, global = true)]
    log_file: Option<PathBuf>,
    /// Log level: off, error, warn, info or debug. Falls back to GAME_LAUNCHER_LOG, then info.
    #[arg(long, global = true)]
    log_level: Option<String>,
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
        /// Cheat resource to open at its timing, after a restore point is kept.
        #[arg(long, requires = "tool_version")]
        tool: Option<String>,
        /// Version of `--tool` to open.
        #[arg(long, requires = "tool")]
        tool_version: Option<String>,
    },
    /// Open a cheat tool for a game that is already running. No restore point is kept.
    OpenTool {
        id: i64,
        resource: String,
        version: String,
    },
    /// List play sessions for a game.
    Sessions { id: i64 },
    /// Show first played, last played, and total time for completed and interrupted sessions.
    Stats { id: i64 },
    /// Read and refresh cheat resources for an external Agent. It can never trust, run,
    /// delete or choose a default.
    Cheats {
        #[command(subcommand)]
        command: CheatsAction,
        /// Print one JSON object: {"schemaVersion":1,"items":[],"errors":[]}.
        #[arg(long, global = true)]
        json: bool,
    },
    /// Validate, export, and import structured game guides.
    Guide {
        #[command(subcommand)]
        command: GuideAction,
    },
    #[command(hide = true)]
    Track { id: i64, receipt: PathBuf },
    #[command(hide = true)]
    TrackTool { id: i64, receipt: PathBuf },
}

#[derive(Subcommand)]
enum CheatsAction {
    /// Resources with their game, versions, availability and compatibility.
    List,
    /// One resource in full.
    Info { id: String },
    /// Games with no resource, and resources lacking files or fields.
    Missing,
    /// Resources whose source failed, or with candidates newer than the default.
    Outdated,
    /// Report what importing would do, without writing anything.
    Validate {
        /// manifest.json, a package directory holding one, a ZIP, or a migration export folder.
        /// Repeat for more.
        #[arg(long, required = true)]
        manifest: Vec<PathBuf>,
    },
    /// Import each package. Importing the same package again changes nothing.
    Import {
        /// manifest.json, a package directory holding one, a ZIP, or a migration export folder.
        /// Repeat for more.
        #[arg(long, required = true)]
        manifest: Vec<PathBuf>,
    },
    /// Refresh notes and source status, or append a candidate version. Defaults stay.
    Update {
        id: String,
        #[arg(long)]
        manifest: PathBuf,
    },
    /// Write a portable package of the default version, or of `--version`. With `--history`,
    /// `--game` or `--all`, write a migration export instead: every version, its notes, game
    /// entries, shared defaults, favourite authors and a README. Local trust never goes along.
    Export {
        /// Resource ID.
        #[arg(required_unless_present_any = ["game", "all"], conflicts_with_all = ["game", "all"])]
        id: Option<String>,
        #[arg(long)]
        output: PathBuf,
        #[arg(long, conflicts_with_all = ["history", "game", "all"])]
        version: Option<String>,
        /// Export the resource with its whole history as a migration export.
        #[arg(long, requires = "id")]
        history: bool,
        /// Export every resource of this game.
        #[arg(long, conflicts_with = "all")]
        game: Option<i64>,
        /// Export the whole library.
        #[arg(long)]
        all: bool,
    },
    /// Fill the Agent templates for one game, or over the whole library. Nothing is imported.
    Prompts {
        /// Template ID without `.md`, e.g. find-game-cheats. Defaults to all six.
        #[arg(long = "template")]
        templates: Vec<String>,
        /// Game ID the single-game templates describe.
        #[arg(long)]
        game: Option<i64>,
        /// Folder the local-only template is limited to.
        #[arg(long)]
        directory: Option<PathBuf>,
        /// Override a filled field, as `name=value`. Names: gameNameZh, gameName, channel,
        /// platform, exeName, gameVersion, resources, preferences, missingGames.
        #[arg(long = "field")]
        fields: Vec<String>,
        /// Write one Markdown file per template here. Nothing is written without it.
        #[arg(long)]
        out: Option<PathBuf>,
    },
    /// Run the Agent on one game's filled prompt and report the package it leaves. Nothing is
    /// imported; review the report, then import with `cheats import`.
    Run {
        /// Template to run. Only find-game-cheats can be run for the player in this version.
        #[arg(long, default_value = "find-game-cheats")]
        template: String,
        /// Game ID to find cheats for.
        #[arg(long)]
        game: i64,
        /// Command template for this run only. Never saved to agent.json.
        #[arg(long)]
        command: Option<String>,
        /// Minutes the Agent may run before its process tree is ended. Fractions are allowed.
        #[arg(long, default_value_t = DEFAULT_TIMEOUT.as_secs_f64() / 60.0, value_parser = parse_timeout_minutes)]
        timeout: f64,
    },
}

/// `--timeout` in minutes, refused unless it is a finite number that fits in a `Duration`.
fn parse_timeout_minutes(text: &str) -> Result<f64, String> {
    let minutes: f64 = text
        .parse()
        .map_err(|_| format!("--timeout 需要以分钟为单位的数字：{text}"))?;
    if !minutes.is_finite() || minutes < 0.0 {
        return Err(format!("--timeout 需要不小于 0 的分钟数：{text}"));
    }
    std::time::Duration::try_from_secs_f64(minutes * 60.0)
        .map_err(|_| format!("--timeout 太大：{text}"))?;
    Ok(minutes)
}

/// `--field name=value` pairs, kept as given so an empty value clears a field.
fn prompt_fields(values: &[String]) -> Result<Vec<(String, String)>> {
    values
        .iter()
        .map(|pair| {
            let (name, value) = pair
                .split_once('=')
                .with_context(|| format!("--field 需要 name=value 形式：{pair}"))?;
            Ok((name.to_owned(), value.to_owned()))
        })
        .collect()
}

fn cheats(directory: &std::path::Path, command: CheatsAction) -> Result<agent::Report> {
    // A run opens the library only to fill the prompt and to validate the package, so it keeps
    // its own path instead of going through the shared `Library::open` below.
    if let CheatsAction::Run {
        template,
        game,
        command,
        timeout,
    } = command
    {
        let cancel = game_launcher::agent_run::Canceller::shared();
        game_launcher::agent_run::install_ctrl_c();
        let options = agent::RunOptions {
            data_dir: directory,
            template: &template,
            game,
            command,
            timeout: std::time::Duration::try_from_secs_f64(timeout * 60.0)
                .unwrap_or(DEFAULT_TIMEOUT),
            cancel,
        };
        return agent::run(&options);
    }
    let mut library = Library::open(directory)?;
    match command {
        CheatsAction::List => agent::list(&library),
        CheatsAction::Info { id } => agent::info(&library, &id),
        CheatsAction::Missing => agent::missing(&library),
        CheatsAction::Outdated => agent::outdated(&library),
        CheatsAction::Validate { manifest } => agent::import(&mut library, &manifest, false),
        CheatsAction::Import { manifest } => agent::import(&mut library, &manifest, true),
        CheatsAction::Update { id, manifest } => agent::update(&mut library, &id, &manifest),
        CheatsAction::Export {
            id,
            output,
            version,
            history,
            game,
            all,
        } => match (id, game) {
            (Some(id), _) if !history => agent::export(&library, &id, version.as_deref(), &output),
            (Some(resource), _) => {
                agent::export_migration(&library, &ExportScope::Resource { resource }, &output)
            }
            (None, Some(game)) => {
                agent::export_migration(&library, &ExportScope::Game { game }, &output)
            }
            (None, None) if all => agent::export_migration(&library, &ExportScope::Library, &output),
            (None, None) => unreachable!("clap requires an ID, --game or --all"),
        },
        CheatsAction::Prompts {
            templates,
            game,
            directory: local,
            fields,
            out,
        } => {
            let mut typed = prompt_fields(&fields)?;
            if let Some(local) = local {
                // The flag wins over a `directory=` field given beside it.
                typed.push(("directory".into(), local.display().to_string()));
            }
            let ids: Vec<&str> = templates.iter().map(String::as_str).collect();
            let report = agent::prompts(&library, &ids, game, &typed)?;
            if let Some(out) = out {
                agent::write_prompts(&out, &report.items)?;
            }
            Ok(report)
        }
        CheatsAction::Run { .. } => unreachable!("the run branch returns above"),
    }
}

/// Items go to stdout; errors are repeated on stderr. Any error makes the exit code nonzero.
fn report_cheats(report: &agent::Report, json: bool) -> Result<ExitCode> {
    if json {
        println!("{}", serde_json::to_string(report)?);
    } else {
        for item in &report.items {
            // A filled prompt prints as the Markdown an Agent reads, so it can be redirected.
            if let Some(text) = item["text"].as_str() {
                println!("{text}");
            } else if item["status"] == "needs_game" {
                println!(
                    "{} · 请用 --game ID 选择游戏",
                    item["template"].as_str().unwrap_or_default()
                );
            } else if let Some(line) = agent::run_line(&item) {
                // A run prints its summary line, then the last of its log, which is what the
                // player needs to see why it ended as it did.
                println!("{line}");
                if let Some(log) = item["logPath"].as_str() {
                    for tail in agent::log_tail(std::path::Path::new(log), 20) {
                        println!("  {tail}");
                    }
                }
            } else {
                println!("{}", agent::line(item));
            }
        }
    }
    for error in &report.errors {
        match error.item.as_str() {
            Some(item) => eprintln!("{} · {} · {}", error.code, item, error.message),
            None => eprintln!("{} · {}", error.code, error.message),
        }
    }
    Ok(if report.failed() {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    })
}

#[derive(Subcommand)]
enum GuideAction {
    /// Validate a guide JSON file without touching the library database.
    Validate {
        #[arg(long)]
        file: PathBuf,
        /// Print a machine-readable JSON validation report.
        #[arg(long)]
        json: bool,
    },
    /// Export the current guide JSON (without progress) for a game entry.
    Export {
        #[arg(long)]
        game: i64,
        #[arg(long)]
        out: PathBuf,
    },
    /// Validate and import a guide JSON file into a game entry.
    Import {
        #[arg(long)]
        game: i64,
        #[arg(long)]
        file: PathBuf,
        /// Allow overwriting when completed progress or guide kind would be lost.
        #[arg(long, conflicts_with = "reset_progress")]
        allow_progress_loss: bool,
        /// Discard existing progress and start a fresh epoch on import.
        #[arg(long, conflicts_with = "allow_progress_loss")]
        reset_progress: bool,
        /// Validate and reconcile without writing to the database.
        #[arg(long)]
        dry_run: bool,
        /// Print a machine-readable JSON report.
        #[arg(long)]
        json: bool,
    },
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

fn main() -> Result<ExitCode> {
    let cli = Cli::parse();
    let directory = data_dir()?;
    let _usage = game_launcher::update::usage(&directory)?;
    install_logging(&cli);
    log::info!(
        target: "cli",
        "启动 pid={} 参数={:?}",
        std::process::id(),
        std::env::args().collect::<Vec<_>>()
    );
    match dispatch(cli.command, directory) {
        Ok(code) => Ok(code),
        Err(error) => {
            log::error!(target: "cli", "命令失败 · {error:#}");
            Err(error)
        }
    }
}

fn resolve_log_level(
    flag: Option<&str>,
    env: Option<game_launcher::logging::Level>,
) -> game_launcher::logging::Level {
    flag.and_then(game_launcher::logging::Level::parse)
        .or(env)
        .unwrap_or(game_launcher::logging::Level::Info)
}

fn install_logging(cli: &Cli) {
    let Some(file) = cli.log_file.clone().or_else(game_launcher::logging::env_file) else {
        return;
    };
    let level = resolve_log_level(
        cli.log_level.as_deref(),
        game_launcher::logging::env_level(),
    );
    if let Err(error) = game_launcher::logging::install(&file, level) {
        eprintln!("日志不可用 · {error:#}");
    }
}

fn dispatch(command: Action, directory: PathBuf) -> Result<ExitCode> {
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
            // Clap guarantees `--tool` and `--tool-version` come together.
            let tool = tool
                .zip(tool_version)
                .map(|(resource, version)| ToolRequest { resource, version });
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
            let tool = ToolRequest { resource, version };
            let status = open_tool_while_running(&std::env::current_exe()?, &directory, id, &tool)?;
            println!("{}", serde_json::to_string(&status)?);
            if status.state == game_launcher::ToolState::Failed {
                anyhow::bail!("{}", status.message.as_deref().unwrap_or("工具未能打开"));
            }
        }
        Action::Cheats { command, json } => {
            let report = cheats(&directory, command).unwrap_or_else(|e| agent::Report::failure(&e));
            return report_cheats(&report, json);
        }
        Action::Guide { command } => {
            return run_guide(&directory, command);
        }
        Action::Track { id, receipt } => track(&std::env::current_dir()?, id, &receipt)?,
        Action::TrackTool { id, receipt } => track_tool(&std::env::current_dir()?, id, &receipt)?,
    }
    Ok(ExitCode::SUCCESS)
}

fn read_guide_bytes(path: &std::path::Path) -> Result<Vec<u8>> {
    use std::io::Read;
    let file = std::fs::File::open(path)
        .with_context(|| format!("无法读取攻略文件 {}", path.display()))?;
    let mut bytes = Vec::new();
    // Cap at MAX_FILE_BYTES + 1 so oversized inputs trigger `file_too_large` without blowing memory.
    file.take((MAX_FILE_BYTES as u64) + 1)
        .read_to_end(&mut bytes)
        .with_context(|| format!("无法读取攻略文件 {}", path.display()))?;
    Ok(bytes)
}

fn write_atomic_utf8(path: &std::path::Path, content: &str) -> Result<()> {
    use std::io::Write;
    let parent = match path.parent() {
        Some(dir) if !dir.as_os_str().is_empty() => {
            std::fs::create_dir_all(dir)
                .with_context(|| format!("无法创建输出目录 {}", dir.display()))?;
            dir
        }
        _ => std::path::Path::new("."),
    };
    let mut staging = tempfile::Builder::new()
        .prefix(".guide-export-")
        .suffix(".tmp")
        .tempfile_in(parent)
        .with_context(|| format!("无法在 {} 创建临时文件", parent.display()))?;
    staging.write_all(content.as_bytes())?;
    staging.flush()?;
    staging.as_file().sync_all()?;
    staging
        .persist(path)
        .map_err(|e| anyhow::Error::new(e.error))
        .with_context(|| format!("无法写入攻略文件 {}", path.display()))?;
    Ok(())
}

fn guide_kind_label(kind: GuideKind) -> &'static str {
    match kind {
        GuideKind::Walkthrough => "walkthrough",
        GuideKind::Reference => "reference",
    }
}

fn print_validation_errors(errors: &[game_launcher::guide::ValidationError]) {
    for error in errors {
        eprintln!("[{}] {} - {}", error.code, error.path, error.message);
    }
}

fn emit_guide_json_error(error: &str, message: String) -> Result<ExitCode> {
    println!(
        "{}",
        serde_json::json!({
            "ok": false,
            "error": error,
            "message": message,
        })
    );
    Ok(ExitCode::FAILURE)
}

fn run_guide(directory: &std::path::Path, command: GuideAction) -> Result<ExitCode> {
    match command {
        GuideAction::Validate { file, json } => {
            let bytes = match read_guide_bytes(&file) {
                Ok(bytes) => bytes,
                Err(err) => {
                    if json {
                        println!(
                            "{}",
                            serde_json::json!({
                                "ok": false,
                                "errors": [{
                                    "path": "$",
                                    "code": "io_error",
                                    "message": format!("{err:#}"),
                                }],
                                "summary": null,
                            })
                        );
                        return Ok(ExitCode::FAILURE);
                    }
                    return Err(err);
                }
            };
            let report = validate_json(&bytes);
            if json {
                println!("{}", serde_json::to_string(&report)?);
            } else if report.ok {
                if let Some(summary) = &report.summary {
                    println!(
                        "校验通过 · 类型={} 节点={} 事件={} 不可逆={} 参考分区={}",
                        guide_kind_label(summary.guide_kind),
                        summary.nodes,
                        summary.events,
                        summary.missables,
                        summary.sections,
                    );
                } else {
                    println!("校验通过");
                }
            } else {
                print_validation_errors(&report.errors);
            }
            Ok(if report.ok {
                ExitCode::SUCCESS
            } else {
                ExitCode::FAILURE
            })
        }
        GuideAction::Export { game, out } => {
            let library = Library::open(directory)?;
            let Some(guide_json) = library.export_guide(game)? else {
                anyhow::bail!("游戏条目 {game} 当前没有有效攻略");
            };
            write_atomic_utf8(&out, &guide_json)?;
            println!("已导出游戏条目 {game} 的攻略至 {}", out.display());
            Ok(ExitCode::SUCCESS)
        }
        GuideAction::Import {
            game,
            file,
            allow_progress_loss,
            reset_progress,
            dry_run,
            json,
        } => {
            let bytes = match read_guide_bytes(&file) {
                Ok(bytes) => bytes,
                Err(err) => {
                    if json {
                        return emit_guide_json_error("io_error", format!("{err:#}"));
                    }
                    return Err(err);
                }
            };
            let mode = if allow_progress_loss {
                GuideImportMode::AllowProgressLoss
            } else if reset_progress {
                GuideImportMode::ResetProgress
            } else {
                GuideImportMode::Safe
            };
            let mut library = match Library::open(directory) {
                Ok(lib) => lib,
                Err(err) => {
                    if json {
                        return emit_guide_json_error("io_error", format!("{err:#}"));
                    }
                    return Err(err);
                }
            };
            match library.import_guide(game, &bytes, mode, dry_run) {
                Ok(report) => {
                    if json {
                        println!("{}", serde_json::to_string(&report)?);
                    } else {
                        let prefix = if report.dry_run {
                            "预演通过（未写入）"
                        } else {
                            "导入成功"
                        };
                        println!(
                            "{prefix} · 匹配节点={} 新增节点={} 移除已完成节点={} 移除已完成事件={} 类型变更={} 重置进度={}",
                            report.reconciliation.matched_nodes,
                            report.reconciliation.added_nodes,
                            report.reconciliation.removed_completed_nodes,
                            report.reconciliation.removed_completed_events,
                            if report.reconciliation.kind_changed {
                                "是"
                            } else {
                                "否"
                            },
                            if report.progress_reset { "是" } else { "否" },
                        );
                    }
                    Ok(ExitCode::SUCCESS)
                }
                Err(GuideError::Validation(report)) => {
                    if json {
                        println!("{}", serde_json::to_string(&report)?);
                    } else {
                        print_validation_errors(&report.errors);
                    }
                    Ok(ExitCode::FAILURE)
                }
                Err(GuideError::ProgressLossBlocked(rec)) => {
                    let hint = format!(
                        "如需保留原攻略，请先运行 game-launcher guide export --game {game} --out <path>"
                    );
                    if json {
                        println!(
                            "{}",
                            serde_json::json!({
                                "ok": false,
                                "error": "progress_loss_blocked",
                                "removed_completed_nodes": rec.removed_completed_nodes,
                                "removed_completed_events": rec.removed_completed_events,
                                "removed_completed_node_ids": rec.removed_completed_node_ids,
                                "removed_completed_event_ids": rec.removed_completed_event_ids,
                                "kind_changed": rec.kind_changed,
                                "hint": hint,
                            })
                        );
                    } else {
                        eprintln!("导入已阻止：为保护已有游玩进度，未覆盖当前攻略。");
                        eprintln!(
                            "受影响计数：移除已完成节点={} 移除已完成事件={} 类型变更={}",
                            rec.removed_completed_nodes,
                            rec.removed_completed_events,
                            if rec.kind_changed { "是" } else { "否" },
                        );
                        if !rec.removed_completed_node_ids.is_empty() {
                            eprintln!(
                                "受影响已完成节点 ID：{}",
                                rec.removed_completed_node_ids.join(", ")
                            );
                        }
                        if !rec.removed_completed_event_ids.is_empty() {
                            eprintln!(
                                "受影响已完成事件 ID：{}",
                                rec.removed_completed_event_ids.join(", ")
                            );
                        }
                        eprintln!("{hint}");
                    }
                    Ok(ExitCode::FAILURE)
                }
                Err(err) => {
                    let code = match err {
                        GuideError::StaleGuide(_) => "stale_guide",
                        GuideError::InvalidOperation(_) => "invalid_operation",
                        GuideError::Validation(_) | GuideError::ProgressLossBlocked(_) => {
                            unreachable!()
                        }
                    };
                    if json {
                        emit_guide_json_error(code, err.to_string())
                    } else {
                        eprintln!("{err}");
                        Ok(ExitCode::FAILURE)
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use game_launcher::logging::Level;

    #[test]
    fn cli_without_log_level_leaves_flag_unset() {
        let cli = Cli::try_parse_from(["game-launcher", "list"]).unwrap();
        assert_eq!(cli.log_level, None);
    }

    #[test]
    fn resolve_log_level_prefers_flag_then_env_then_info() {
        assert_eq!(resolve_log_level(None, Some(Level::Debug)), Level::Debug);
        assert_eq!(
            resolve_log_level(Some("warn"), Some(Level::Debug)),
            Level::Warn
        );
        assert_eq!(resolve_log_level(None, None), Level::Info);
        assert_eq!(
            resolve_log_level(Some("invalid"), Some(Level::Error)),
            Level::Error
        );
    }

    #[test]
    fn guide_import_flags_allow_progress_loss_and_reset_progress_conflict() {
        let err = Cli::try_parse_from([
            "game-launcher",
            "guide",
            "import",
            "--game",
            "1",
            "--file",
            "g.json",
            "--allow-progress-loss",
            "--reset-progress",
        ]);
        assert!(err.is_err());

        let parsed = Cli::try_parse_from([
            "game-launcher",
            "guide",
            "import",
            "--game",
            "7",
            "--file",
            "g.json",
            "--dry-run",
            "--json",
        ])
        .unwrap();
        match parsed.command {
            Action::Guide {
                command:
                    GuideAction::Import {
                        game,
                        allow_progress_loss,
                        reset_progress,
                        dry_run,
                        json,
                        ..
                    },
            } => {
                assert_eq!(game, 7);
                assert!(!allow_progress_loss);
                assert!(!reset_progress);
                assert!(dry_run);
                assert!(json);
            }
            _ => panic!("expected guide import"),
        }
    }
}
