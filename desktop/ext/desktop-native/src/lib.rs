//! desktop-native: the app's Rust (nshm). Exposes the `game-launcher` core to TSX.
//! TypeScript declarations are generated into `.nsh/types/desktop-native.d.ts`.

mod cheats;
mod covers;
mod guide;
mod logs;
mod reference;
mod updates;
mod types;

use game_launcher as gl;
use nsh_core::prelude::*;
use nsh_base::theme;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use types::*;

/// What the nshm exports to TSX, imported from `desktop-native`.
#[native_module("desktop-native")]
fn native(registry: &mut Registry) {
    registry.class::<Desktop>().register::<Badge>().module::<Format>().class::<Counter>();
}

/// The game library, opened once at startup.
#[class]
pub struct Desktop {
    library: Mutex<gl::Library>,
    directory: PathBuf,
    cli: PathBuf,
    updates: Arc<updates::Updates>,
}

#[class]
impl Desktop {
    /// Opens the game library.
    pub fn new() -> Result<Desktop, String> {
        logs::hook();
        let directory = gl::data_dir().map_err(anyhow_text)?;
        logs::init(&directory);
        let updates = match updates::Updates::open(&directory) {
            Ok(updates) => Arc::new(updates),
            Err(error) => {
                // As the Tauri shell exited before opening its window, a failed trial or a
                // second copy ends here so the updater sees the startup fail at once.
                logs::error("updates", &format!("启动失败 · {error:#}"));
                std::process::exit(1);
            }
        };
        let library = log_cmd_err(
            "desktop_new",
            gl::Library::open(&directory).map_err(anyhow_text),
        )?;
        let cli = log_cmd_err(
            "desktop_new",
            std::env::current_exe().map_err(|error| error.to_string()),
        )?
        .with_file_name("game-launcher.exe");
        Ok(Desktop {
            library: Mutex::new(library),
            directory,
            cli,
            updates,
        })
    }

    /// Shows the system's file or folder dialog; the path chosen, `None` when cancelled.
    pub async fn choose_path(this: Instance<Self>, kind: PathKind) -> Result<Option<String>, String> {
        let _ = this;
        use nsh_core::file_dialog::{FileFilter, OpenDialog};
        let dialog = match kind {
            PathKind::Screenshots => OpenDialog::folders().title("选择截图保存位置"),
            PathKind::Executable => OpenDialog::files()
                .title("选择游戏程序")
                .filter(FileFilter::new("游戏程序", ["exe"])),
            PathKind::WorkingDirectory => OpenDialog::folders().title("选择工作目录"),
            PathKind::DriveRoot => OpenDialog::folders().title("选择「我的云端硬盘」"),
            PathKind::LegacySaveDirectory => OpenDialog::folders().title("选择旧版 Drive 存档目录"),
            PathKind::SaveDirectory => OpenDialog::folders().title("选择存档位置"),
            PathKind::Cover => OpenDialog::files()
                .title("选择游戏封面")
                .filter(FileFilter::new("JPEG 或 PNG 封面", ["jpg", "jpeg", "png"])),
            PathKind::CheatFile => OpenDialog::files()
                .title("选择金手指文件")
                .filter(FileFilter::new(
                    "CT、Trainer、ZIP、文本、清单或网址",
                    ["ct", "exe", "zip", "txt", "json", "url"],
                )),
            PathKind::CheatFolder => OpenDialog::folders().title("选择金手指目录"),
            PathKind::CheatEngine => OpenDialog::files()
                .title("选择 Cheat Engine 程序")
                .filter(FileFilter::new("Cheat Engine", ["exe"])),
            PathKind::CheatExport => OpenDialog::folders().title("选择导出位置"),
            PathKind::CheatMigration => OpenDialog::folders().title("选择金手指迁移导出目录"),
            PathKind::GuideFile => OpenDialog::files()
                .title("选择攻略 JSON 文件")
                .filter(FileFilter::new("攻略 JSON", ["json"])),
        };
        let picked = log_cmd_err(
            "choose_path",
            pick_paths(dialog).await.map_err(|error| error.to_string()),
        )?;
        Ok(picked
            .and_then(|paths| paths.into_iter().next())
            .map(|path| path.display().to_string()))
    }

    /// Games in the library.
    pub fn games(&self, archived: Option<bool>, recent: Option<bool>) -> Result<GameList, String> {
        let library = log_cmd_err("games", self.library.lock().map_err(|error| error.to_string()))?;
        let entries = log_cmd_err(
            "games",
            library
                .browse(archived.unwrap_or_default(), recent.unwrap_or_default())
                .map_err(|error| error.to_string()),
        )?;
        Ok(GameList {
            entries: entries.into_iter().map(Into::into).collect(),
            measure_startup: false,
        })
    }

    /// Games in the library with their overview fields.
    pub fn library_overview(&self, archived: bool) -> Result<GameOverviewList, String> {
        let library = log_cmd_err(
            "library_overview",
            self.library.lock().map_err(|error| error.to_string()),
        )?;
        let entries = log_cmd_err(
            "library_overview",
            library.browse_overview(archived).map_err(anyhow_text),
        )?;
        Ok(GameOverviewList {
            entries: entries.into_iter().map(Into::into).collect(),
            measure_startup: false,
        })
    }

    /// Details of one game entry.
    pub fn game_details(&self, id: i64) -> Result<EntryDetails, String> {
        let library = log_cmd_err(
            "game_details",
            self.library.lock().map_err(|error| error.to_string()),
        )?;
        log_cmd_err(
            "game_details",
            library.entry_details(id).map(Into::into).map_err(anyhow_text),
        )
    }

    /// Play history totals of one game entry.
    pub fn play_stats(&self, id: i64) -> Result<PlayStats, String> {
        let library = log_cmd_err(
            "play_stats",
            self.library.lock().map_err(|error| error.to_string()),
        )?;
        log_cmd_err(
            "play_stats",
            library.play_stats(id).map(Into::into).map_err(anyhow_text),
        )
    }

    /// Adds a game entry.
    pub async fn add_game(
        this: Instance<Self>,
        title: String,
        installation: Installation,
        cover: Option<String>,
        online_cover: Option<OnlineCover>,
    ) -> Result<GameSave, String> {
        let directory = this.with(|desktop| desktop.directory.clone());
        let installation = installation.into_core();
        let local = cover.map(|path| gl::CoverEdit::Set(PathBuf::from(path)));
        let (cover, cover_warning) = match covers::resolve_selection(online_cover, local).await {
            Ok(selection) => selection,
            Err(result) => return Ok(result),
        };
        let game = run("add_game", directory, move |directory| {
            gl::Library::open(directory)?.add_with_cover(title, installation, cover)
        })
        .await?;
        Ok(GameSave::Saved {
            game: game.into(),
            cover_warning,
        })
    }

    /// Edits a game entry.
    pub async fn edit_game(
        this: Instance<Self>,
        id: i64,
        edit: GameEdit,
        online_cover: Option<OnlineCover>,
    ) -> Result<GameSave, String> {
        let directory = this.with(|desktop| desktop.directory.clone());
        let mut edit = edit.into_core();
        let local = edit.cover.take();
        let (cover, cover_warning) = match covers::resolve_selection(online_cover, local).await {
            Ok(selection) => selection,
            Err(result) => return Ok(result),
        };
        edit.cover = cover;
        let game = run("edit_game", directory, move |directory| {
            gl::Library::open(directory)?.edit(id, edit)
        })
        .await?;
        Ok(GameSave::Saved {
            game: game.into(),
            cover_warning,
        })
    }

    /// Archives or unarchives a game entry.
    pub async fn set_archived(
        this: Instance<Self>,
        id: i64,
        archived: bool,
    ) -> Result<(), String> {
        let directory = this.with(|desktop| desktop.directory.clone());
        run("set_archived", directory, move |directory| {
            gl::Library::open(directory)?.set_archived(id, archived)
        })
        .await
    }

    /// Likes or unlikes a game entry.
    pub async fn set_liked(
        this: Instance<Self>,
        id: i64,
        liked: bool,
    ) -> Result<(), String> {
        let directory = this.with(|desktop| desktop.directory.clone());
        run("set_liked", directory, move |directory| {
            gl::Library::open(directory)?.set_liked(id, liked)
        })
        .await
    }

    /// Launches a game, optionally with a tool.
    pub async fn launch_game(
        this: Instance<Self>,
        id: i64,
        choice: Option<LaunchChoice>,
        tool: Option<ToolRequest>,
    ) -> Result<LaunchOutcome, String> {
        let (directory, cli) = this.with(|desktop| {
            (desktop.directory.clone(), desktop.cli.clone())
        });
        let choice = choice
            .map(LaunchChoice::into_core)
            .unwrap_or(gl::LaunchChoice::Automatic);
        let tool = tool.map(ToolRequest::into_core);
        logs::info(
            "desktop",
            &format!(
                "发起启动 game={id} with_tool={} cli={}",
                tool.is_some(),
                cli.display()
            ),
        );
        let outcome = run("launch_game", directory, move |directory| {
            gl::launch_with_tool(&cli, directory, id, &choice, tool.as_ref())
        })
        .await?;
        match &outcome {
            gl::LaunchOutcome::Launched(receipt) => logs::info(
                "desktop",
                &format!(
                    "启动成功 game={id} session={} game_pid={} worker_pid={}",
                    receipt.session_id, receipt.game_pid, receipt.worker_pid
                ),
            ),
            gl::LaunchOutcome::NeedsChoice(_) => logs::info(
                "desktop",
                &format!("启动等待存档选择 game={id}"),
            ),
            gl::LaunchOutcome::ToolBlocked(blocked) => logs::warn(
                "desktop",
                &format!("启动被金手指拦截 game={id} · {}", blocked.message),
            ),
        }
        Ok(outcome.into())
    }

    /// Screenshot capture settings.
    pub async fn screenshot_settings(this: Instance<Self>) -> Result<ScreenshotSettings, String> {
        let directory = this.with(|desktop| desktop.directory.clone());
        let settings = run("screenshot_settings", directory, gl::screenshots::Settings::load).await?;
        log_cmd_err(
            "screenshot_settings",
            ScreenshotSettings::from_core(&settings),
        )
    }

    /// Saves screenshot capture settings.
    pub async fn save_screenshot_settings(
        this: Instance<Self>,
        settings: ScreenshotSettings,
    ) -> Result<(), String> {
        let directory = this.with(|desktop| desktop.directory.clone());
        let settings = log_cmd_err("save_screenshot_settings", settings.into_core())?;
        run("save_screenshot_settings", directory, move |directory| {
            settings.save(directory)
        })
        .await
    }

    /// Opens a game's screenshot folder.
    pub async fn open_screenshots(this: Instance<Self>, id: i64) -> Result<(), String> {
        let directory = this.with(|desktop| desktop.directory.clone());
        run("open_screenshots", directory, move |directory| {
            let folder = gl::screenshots::folder(directory, id)?;
            std::process::Command::new("explorer.exe")
                .arg(folder)
                .spawn()?;
            Ok(())
        })
        .await
    }

    /// Cloud drive settings.
    pub async fn drive_settings(this: Instance<Self>) -> Result<DriveSettings, String> {
        let directory = this.with(|desktop| desktop.directory.clone());
        run("drive_settings", directory, move |directory| {
            gl::Library::open(directory)?
                .drive_settings()
                .map(Into::into)
        })
        .await
    }

    /// Sets the cloud drive root and syncs.
    pub async fn drive_configure(
        this: Instance<Self>,
        root: Option<String>,
    ) -> Result<DriveSync, String> {
        let directory = this.with(|desktop| desktop.directory.clone());
        let root = root.map(PathBuf::from);
        run("drive_configure", directory, move |directory| {
            gl::Library::open(directory)?.configure_drive(root)?;
            sync_drive_logged(directory).map(Into::into)
        })
        .await
    }

    /// Syncs the library and cheats with the cloud drive.
    pub async fn drive_sync(this: Instance<Self>) -> Result<DriveSync, String> {
        let directory = this.with(|desktop| desktop.directory.clone());
        run("drive_sync", directory, |directory| {
            sync_drive_logged(directory).map(Into::into)
        })
        .await
    }

    /// Links two entries in the cloud drive.
    pub async fn link_game(
        this: Instance<Self>,
        source: i64,
        target: i64,
        choice: Option<InstallationChoice>,
    ) -> Result<DriveSync, String> {
        let directory = this.with(|desktop| desktop.directory.clone());
        let choice = choice.map(InstallationChoice::into_core);
        run("link_game", directory, move |directory| {
            gl::associate_game(directory, source, target, choice)?;
            sync_drive_logged(directory).map(Into::into)
        })
        .await
    }

    /// Save status of one game entry.
    pub async fn save_status(this: Instance<Self>, id: i64) -> Result<SaveStatus, String> {
        let directory = this.with(|desktop| desktop.directory.clone());
        run("save_status", directory, move |directory| {
            gl::save_status(directory, id).map(Into::into)
        })
        .await
    }

    /// Uses a legacy save folder and syncs.
    pub async fn save_legacy_folder(
        this: Instance<Self>,
        id: i64,
        folder: String,
    ) -> Result<DriveSync, String> {
        let directory = this.with(|desktop| desktop.directory.clone());
        let folder = PathBuf::from(folder);
        run("save_legacy_folder", directory, move |directory| {
            gl::configure_save_sync(directory, id, Some(folder))?;
            sync_drive_logged(directory).map(Into::into)
        })
        .await
    }

    /// Lists save versions.
    pub async fn save_versions(
        this: Instance<Self>,
        id: i64,
        source: SaveSource,
    ) -> Result<Vec<SaveVersion>, String> {
        let directory = this.with(|desktop| desktop.directory.clone());
        let source = source.into_core();
        run("save_versions", directory, move |directory| {
            gl::list_save_versions(directory, id, source)
                .map(|versions| versions.into_iter().map(Into::into).collect())
        })
        .await
    }

    /// Takes a save snapshot.
    pub async fn save_snapshot(this: Instance<Self>, id: i64) -> Result<SaveVersion, String> {
        let directory = this.with(|desktop| desktop.directory.clone());
        run("save_snapshot", directory, move |directory| {
            gl::snapshot_game(directory, id).map(Into::into)
        })
        .await
    }

    /// Restores a save version and launches the game.
    pub async fn save_restore_launch(
        this: Instance<Self>,
        id: i64,
        selection: RestoreSelection,
    ) -> Result<(), String> {
        let (directory, cli) = this.with(|desktop| {
            (desktop.directory.clone(), desktop.cli.clone())
        });
        let selection = selection.into_core();
        logs::info(
            "desktop",
            &format!(
                "发起恢复存档并启动 game={id} version={} cli={}",
                selection.version,
                cli.display()
            ),
        );
        let receipt = run("save_restore_launch", directory, move |directory| {
            gl::restore_and_launch(&cli, directory, id, &selection)
        })
        .await?;
        logs::info(
            "desktop",
            &format!(
                "恢复存档并启动成功 game={id} session={} game_pid={} worker_pid={}",
                receipt.session_id, receipt.game_pid, receipt.worker_pid
            ),
        );
        Ok(())
    }

    /// Writes startup metrics when `GAME_LAUNCHER_READY_FILE` is set.
    pub fn library_ready(
        &self,
        entries: usize,
        covered_entries: usize,
        visible_covers: usize,
        decoded_covers: usize,
    ) -> Result<(), String> {
        if let Some(file) = std::env::var_os("GAME_LAUNCHER_READY_FILE") {
            let metrics = serde_json::json!({
                "entries": entries,
                "covered_entries": covered_entries,
                "visible_covers": visible_covers,
                "decoded_covers": decoded_covers,
            });
            log_cmd_err(
                "library_ready",
                std::fs::write(file, metrics.to_string()).map_err(|error| error.to_string()),
            )?;
        }
        Ok(())
    }

    // -- Cheats: migrated from `desktop/src/cheats.rs` (28 commands). Payloads are JSON values
    // whose shapes match the old Tauri commands, so the ported TS logic works unchanged.

    /// The cheat catalog: games with defaults, resources with versions, authors and the trash.
    pub async fn cheat_catalog(this: Instance<Self>) -> Result<serde_json::Value, String> {
        let directory = this.with(|desktop| desktop.directory.clone());
        run("cheat_catalog", directory, cheats::catalog_value).await
    }

    /// Fills the Agent prompt templates; the provided fields win over the library's.
    pub async fn cheat_prompts(
        this: Instance<Self>,
        templates: Vec<String>,
        game: Option<i64>,
        fields: BTreeMap<String, String>,
    ) -> Result<serde_json::Value, String> {
        let directory = this.with(|desktop| desktop.directory.clone());
        run("cheat_prompts", directory, move |directory| {
            cheats::prompts_value(directory, &templates, game, &fields)
        })
        .await
    }

    /// Applies one change to the cheat library.
    pub async fn change_cheat(
        this: Instance<Self>,
        change: serde_json::Value,
    ) -> Result<(), String> {
        let directory = this.with(|desktop| desktop.directory.clone());
        run("change_cheat", directory, move |directory| {
            cheats::change_value(directory, change)
        })
        .await
    }

    /// Whether a version's originals are complete and trusted on this device.
    pub async fn inspect_cheat(
        this: Instance<Self>,
        resource: String,
        version: String,
    ) -> Result<bool, String> {
        let directory = this.with(|desktop| desktop.directory.clone());
        run("inspect_cheat", directory, move |directory| {
            cheats::inspect(directory, &resource, &version)
        })
        .await
    }

    /// The Cheat Engine found or chosen on this device.
    pub async fn cheat_engine_status(
        this: Instance<Self>,
    ) -> Result<serde_json::Value, String> {
        let directory = this.with(|desktop| desktop.directory.clone());
        run("cheat_engine_status", directory, cheats::engine_status).await
    }

    /// Chooses a Cheat Engine program on this device; `None` returns to automatic discovery.
    pub async fn choose_cheat_engine(
        this: Instance<Self>,
        path: Option<String>,
    ) -> Result<serde_json::Value, String> {
        let directory = this.with(|desktop| desktop.directory.clone());
        let path = path.map(PathBuf::from);
        run("choose_cheat_engine", directory, move |directory| {
            cheats::choose_engine(directory, path.as_deref())
        })
        .await
    }

    /// Opens the Cheat Engine website in the default browser.
    pub fn open_cheat_engine_site(&self) -> Result<(), String> {
        log_cmd_err("open_cheat_engine_site", cheats::open_engine_site())
    }

    /// What the player sees before confirming local trust.
    pub async fn review_cheat_trust(
        this: Instance<Self>,
        resource: String,
        version: String,
    ) -> Result<serde_json::Value, String> {
        let directory = this.with(|desktop| desktop.directory.clone());
        run("review_cheat_trust", directory, move |directory| {
            cheats::review_trust_value(directory, &resource, &version)
        })
        .await
    }

    /// Confirms the fingerprint the player saw; a fresh copy must still match it.
    pub async fn confirm_cheat_trust(
        this: Instance<Self>,
        resource: String,
        version: String,
        fingerprint: String,
    ) -> Result<(), String> {
        let directory = this.with(|desktop| desktop.directory.clone());
        run("confirm_cheat_trust", directory, move |directory| {
            cheats::confirm_trust_value(directory, &resource, &version, &fingerprint)
        })
        .await
    }

    /// Revokes local trust for one content fingerprint.
    pub async fn revoke_cheat_trust(
        this: Instance<Self>,
        fingerprint: String,
    ) -> Result<(), String> {
        let directory = this.with(|desktop| desktop.directory.clone());
        run("revoke_cheat_trust", directory, move |directory| {
            cheats::revoke_trust_value(directory, &fingerprint)
        })
        .await
    }

    /// Dry-run check: everything a launch would use, nothing started.
    pub async fn check_cheat_tool(
        this: Instance<Self>,
        resource: String,
        version: String,
    ) -> Result<serde_json::Value, String> {
        let directory = this.with(|desktop| desktop.directory.clone());
        run("check_cheat_tool", directory, move |directory| {
            cheats::check_tool_value(directory, &resource, &version)
        })
        .await
    }

    /// How the play button launches a game on this device, and what a cheat launch opens.
    pub async fn cheat_plan(
        this: Instance<Self>,
        id: i64,
    ) -> Result<serde_json::Value, String> {
        let directory = this.with(|desktop| desktop.directory.clone());
        run("cheat_plan", directory, move |directory| {
            cheats::plan_value(directory, id)
        })
        .await
    }

    /// Sets the explicit per-device "always launch with cheats" preference.
    pub async fn set_cheat_preference(
        this: Instance<Self>,
        id: i64,
        always: bool,
    ) -> Result<serde_json::Value, String> {
        let directory = this.with(|desktop| desktop.directory.clone());
        run("set_cheat_preference", directory, move |directory| {
            cheats::set_preference_value(directory, id, always)
        })
        .await
    }

    /// Opens a tool for a game that is already running.
    pub async fn open_cheat_tool(
        this: Instance<Self>,
        id: i64,
        tool: ToolRequest,
    ) -> Result<ToolStatus, String> {
        let (directory, cli) = this.with(|desktop| {
            (desktop.directory.clone(), desktop.cli.clone())
        });
        let tool = tool.into_core();
        logs::info(
            "desktop",
            &format!(
                "发起打开金手指工具 game={id} resource={} version={} cli={}",
                tool.resource,
                tool.version,
                cli.display()
            ),
        );
        let status = run("open_cheat_tool", directory, move |directory| {
            gl::open_tool_while_running(&cli, directory, id, &tool)
        })
        .await?;
        match status.state {
            gl::ToolState::Failed => logs::warn(
                "desktop",
                &format!(
                    "打开金手指工具失败 game={id} resource={} version={} · {}",
                    status.resource,
                    status.version,
                    status.message.as_deref().unwrap_or("")
                ),
            ),
            _ => logs::info(
                "desktop",
                &format!(
                    "打开金手指工具完成 game={id} resource={} version={} state={:?} pid={:?}",
                    status.resource, status.version, status.state, status.pid
                ),
            ),
        }
        Ok(status.into())
    }

    /// Cheat sessions of one game: restore points, open records and exit saves.
    pub async fn cheat_history(
        this: Instance<Self>,
        id: i64,
    ) -> Result<serde_json::Value, String> {
        let directory = this.with(|desktop| desktop.directory.clone());
        run("cheat_history", directory, move |directory| {
            cheats::history_value(directory, id)
        })
        .await
    }

    /// Previews a dropped, pasted or linked cheat input without changing the library.
    pub async fn preview_cheat(
        this: Instance<Self>,
        source: serde_json::Value,
    ) -> Result<serde_json::Value, String> {
        let directory = this.with(|desktop| desktop.directory.clone());
        run("preview_cheat", directory, move |directory| {
            cheats::preview_value(directory, source)
        })
        .await
    }

    /// Imports the reviewed cheat package; returns the resource ID.
    pub async fn import_cheat(
        this: Instance<Self>,
        request: serde_json::Value,
    ) -> Result<String, String> {
        let directory = this.with(|desktop| desktop.directory.clone());
        run("import_cheat", directory, move |directory| {
            cheats::import_value(directory, request)
        })
        .await
    }

    /// Writes a migration export into a new folder under `folder`.
    pub async fn export_cheats(
        this: Instance<Self>,
        scope: serde_json::Value,
        folder: String,
    ) -> Result<serde_json::Value, String> {
        let directory = this.with(|desktop| desktop.directory.clone());
        run("export_cheats", directory, move |directory| {
            cheats::export_value(directory, scope, &folder)
        })
        .await
    }

    /// Imports a migration export, or with `write` off reports what importing would do.
    pub async fn import_cheat_export(
        this: Instance<Self>,
        path: String,
        write: bool,
    ) -> Result<serde_json::Value, String> {
        let directory = this.with(|desktop| desktop.directory.clone());
        run("import_cheat_export", directory, move |directory| {
            cheats::import_export_value(directory, &path, write)
        })
        .await
    }

    /// The command template this device would run. Never saved by reading it.
    pub async fn agent_settings(
        this: Instance<Self>,
    ) -> Result<serde_json::Value, String> {
        let directory = this.with(|desktop| desktop.directory.clone());
        run("agent_settings", directory, cheats::agent_settings_value).await
    }

    /// Stores the player's command template in `agent.json`. Only the player writes it.
    pub async fn save_agent_settings(
        this: Instance<Self>,
        command: String,
    ) -> Result<serde_json::Value, String> {
        let directory = this.with(|desktop| desktop.directory.clone());
        run("save_agent_settings", directory, move |directory| {
            cheats::save_agent_settings_value(directory, &command)
        })
        .await
    }

    /// Agent CLIs found on this device, offered as suggestions.
    pub async fn detect_agents(this: Instance<Self>) -> Result<serde_json::Value, String> {
        let directory = this.with(|desktop| desktop.directory.clone());
        run("detect_agents", directory, |_| cheats::detect_agents_value()).await
    }

    /// Fills the prompt and shows the command line for one game, without starting anything.
    pub async fn agent_prepare(
        this: Instance<Self>,
        game: i64,
    ) -> Result<serde_json::Value, String> {
        let directory = this.with(|desktop| desktop.directory.clone());
        run("agent_prepare", directory, move |directory| {
            cheats::agent_prepare_value(directory, game)
        })
        .await
    }

    /// What the run is doing now, including the log tail and the summary.
    pub async fn agent_view(this: Instance<Self>) -> Result<serde_json::Value, String> {
        let directory = this.with(|desktop| desktop.directory.clone());
        run("agent_view", directory, |_| cheats::agent_view_value()).await
    }

    /// Starts the prepared run in the background.
    pub async fn agent_start(this: Instance<Self>) -> Result<serde_json::Value, String> {
        let directory = this.with(|desktop| desktop.directory.clone());
        run("agent_start", directory, |_| cheats::agent_start_value()).await
    }

    /// Ends the run's whole process tree, or gives up a preparation.
    pub async fn agent_cancel(this: Instance<Self>) -> Result<serde_json::Value, String> {
        let directory = this.with(|desktop| desktop.directory.clone());
        run("agent_cancel", directory, |_| cheats::agent_cancel_value()).await
    }

    /// Forgets a finished run and removes its directory.
    pub async fn agent_discard(this: Instance<Self>) -> Result<serde_json::Value, String> {
        let directory = this.with(|desktop| desktop.directory.clone());
        run("agent_discard", directory, |_| cheats::agent_discard_value()).await
    }

    /// Opens a run's directory in Explorer. Nothing else is opened.
    pub fn agent_open(&self, directory: Option<String>) -> Result<(), String> {
        log_cmd_err("agent_open", cheats::reveal(directory))
    }

    // -- Reference window: migrated from `desktop/src/reference.rs`. The window itself and the
    // global toggle key are driven by TSX through nsh; these keep the persisted layout, the sheet
    // and the fullscreen check.

    /// The reference window's saved layout: opacity, pin state, toggle key and game.
    pub async fn reference_state(this: Instance<Self>) -> Result<serde_json::Value, String> {
        let directory = this.with(|desktop| desktop.directory.clone());
        run("reference_state", directory, reference::state).await
    }

    /// Everything the reference window shows for `game`.
    pub async fn reference_sheet(
        this: Instance<Self>,
        game: i64,
    ) -> Result<serde_json::Value, String> {
        let directory = this.with(|desktop| desktop.directory.clone());
        run("reference_sheet", directory, move |directory| {
            reference::sheet(directory, game)
        })
        .await
    }

    /// Games the reference window can switch to, without archived entries.
    pub async fn reference_games(this: Instance<Self>) -> Result<serde_json::Value, String> {
        let directory = this.with(|desktop| desktop.directory.clone());
        run("reference_games", directory, reference::games).await
    }

    /// Remembers the game picked in the reference window itself.
    pub async fn reference_choose(
        this: Instance<Self>,
        game: Option<i64>,
    ) -> Result<serde_json::Value, String> {
        let directory = this.with(|desktop| desktop.directory.clone());
        run("reference_choose", directory, move |directory| {
            reference::choose(directory, game)
        })
        .await
    }

    /// Makes `game` the one the toggle key opens, without showing the window.
    pub async fn reference_follow(
        this: Instance<Self>,
        game: i64,
    ) -> Result<serde_json::Value, String> {
        let directory = this.with(|desktop| desktop.directory.clone());
        run("reference_follow", directory, move |directory| {
            reference::choose(directory, Some(game))
        })
        .await
    }

    /// Whether the saved toggle key is one the launcher may use.
    pub async fn reference_check_shortcut(
        this: Instance<Self>,
        shortcut: Option<ReferenceShortcut>,
    ) -> Result<(), String> {
        let directory = this.with(|desktop| desktop.directory.clone());
        let shortcut = log_cmd_err(
            "reference_check_shortcut",
            shortcut.map(ReferenceShortcut::into_core).transpose(),
        )?;
        run("reference_check_shortcut", directory, move |directory| {
            reference::check_shortcut(directory, shortcut)
        })
        .await
    }

    /// Saves the reference window's look and toggle key once validated.
    pub async fn reference_configure(
        this: Instance<Self>,
        opacity: f64,
        on_top: bool,
        shortcut: Option<ReferenceShortcut>,
    ) -> Result<serde_json::Value, String> {
        let directory = this.with(|desktop| desktop.directory.clone());
        let shortcut = log_cmd_err(
            "reference_configure",
            shortcut.map(ReferenceShortcut::into_core).transpose(),
        )?;
        run("reference_configure", directory, move |directory| {
            reference::configure(directory, opacity, on_top, shortcut)
        })
        .await
    }

    /// Whether the foreground app runs Direct3D exclusive fullscreen.
    pub fn reference_fullscreen(&self) -> bool {
        reference::exclusive_fullscreen()
    }

    // -- Online covers: migrated from `desktop/src/online_covers.rs`.

    /// Whether a SteamGridDB API key is stored on this machine.
    pub fn cover_configured(&self) -> Result<bool, String> {
        log_cmd_err("cover_configured", covers::cover_configured())
    }

    /// Stores or clears the SteamGridDB API key.
    pub fn configure_cover_key(&self, key: Option<String>) -> Result<(), String> {
        log_cmd_err("configure_cover_key", covers::configure_cover_key(key))
    }

    /// Opens the SteamGridDB API settings page in the default browser.
    pub fn open_cover_key_page(&self) -> Result<(), String> {
        covers::open_cover_key_page()
    }

    /// Searches SteamGridDB games by title.
    pub async fn search_cover_games(
        this: Instance<Self>,
        title: String,
    ) -> Result<Vec<GameMatch>, JsError> {
        let _ = this;
        covers::search_cover_games(title)
            .await
            .map_err(covers::LookupError::into_js)
    }

    /// Portrait covers of a SteamGridDB game.
    pub async fn cover_grids(
        this: Instance<Self>,
        game_id: u32,
    ) -> Result<Vec<Grid>, JsError> {
        let _ = this;
        covers::cover_grids(game_id)
            .await
            .map_err(covers::LookupError::into_js)
    }

    /// A game's stored cover as a data URL, or `None` when it has none.
    pub fn cover_image(&self, id: i64) -> Result<Option<String>, String> {
        let library = log_cmd_err(
            "cover_image",
            self.library.lock().map_err(|error| error.to_string()),
        )?;
        let bytes = log_cmd_err("cover_image", library.cover(id).map_err(anyhow_text))?;
        Ok(bytes.and_then(|bytes| {
            let mime = gl::cover_content_type(&bytes)?;
            use base64::Engine;
            Some(format!(
                "data:{mime};base64,{}",
                base64::engine::general_purpose::STANDARD.encode(bytes)
            ))
        }))
    }

    // -- Logs: migrated from `desktop/src/logs.rs`.

    /// The current log level and the log folder.
    pub fn log_settings(&self) -> LogSettings {
        logs::settings(&self.directory)
    }

    /// Saves and applies the log level; the canonical label.
    pub fn save_log_level(&self, level: String) -> Result<String, String> {
        log_cmd_err("save_log_level", logs::save_level(&self.directory, &level))
    }

    /// Opens the log folder in Explorer.
    pub fn open_logs(&self) -> Result<(), String> {
        log_cmd_err("open_logs", logs::open_folder(&self.directory))
    }

    /// Writes a UI message into the shared desktop log.
    pub fn ui_log(&self, level: String, message: String) {
        logs::ui_log(&level, &message);
    }

    // -- Self-updates: migrated from `desktop/src/updates.rs`. The updater, signature and
    // trial/commit rollback protocol are unchanged.

    /// The version, whether updates are enabled, and the result of the previous install.
    pub async fn update_start(this: Instance<Self>) -> Result<UpdateStart, String> {
        let (updates, directory) = this.with(|desktop| {
            (desktop.updates.clone(), desktop.directory.clone())
        });
        let result = log_cmd_err(
            "update_start",
            blocking(move || updates.start(&directory))
                .await
                .map_err(|error| error.to_string()),
        )?;
        log_cmd_err("update_start", result)
    }

    /// Checks for an update and prepares it; the newer version, or `None` when up to date.
    pub async fn check_update(this: Instance<Self>) -> Result<Option<String>, String> {
        let (updates, directory) = this.with(|desktop| {
            (desktop.updates.clone(), desktop.directory.clone())
        });
        updates.check_update(&directory).await
    }

    /// Download progress in percent (0 when unknown).
    pub fn update_progress(&self) -> u64 {
        self.updates.progress()
    }

    /// Installs a prepared update; `false` while a game or another copy is running.
    ///
    /// Returns `true` once the updater worker is started. The caller then quits
    /// the app (TS: `Application.quit()`): the shell's exclusive lock on
    /// `launcher.lock` has to go before the worker can replace the files. This
    /// cannot quit from here: a synchronous class method runs in the JS call,
    /// where the core's reactive runtime is not entered.
    pub fn install_update(&self) -> Result<bool, String> {
        log_cmd_err(
            "install_update",
            self.updates
                .install(&self.directory)
                .map(|installed| matches!(installed, updates::Installed::Started)),
        )
    }

    /// Opens the release page in the browser.
    pub fn release_page(&self) -> Result<(), String> {
        log_cmd_err("release_page", updates::release_page())
    }

    // -- Game guides: bridge to `src/guide.rs` and `src/library/guide_sync.rs`.

    /// Validates and opens an external `http://` or `https://` URL in the default browser.
    pub fn open_external_url(&self, url: String) -> Result<(), String> {
        guide::open_http_url(&url)
    }

    /// Fills a game-guide Agent prompt template (`create-game-guide` or `update-game-guide`).
    pub async fn guide_prompt(
        this: Instance<Self>,
        game_id: i64,
        template_id: String,
        user_feedback: Option<String>,
    ) -> Result<String, String> {
        let (directory, cli) = this.with(|desktop| {
            (desktop.directory.clone(), desktop.cli.clone())
        });
        // Inner errors are already logged with metadata-only formatting inside `guide.rs`.
        log_cmd_err(
            "guide_prompt",
            blocking(move || {
                guide::guide_prompt(
                    &directory,
                    &cli,
                    game_id,
                    &template_id,
                    user_feedback.as_deref(),
                )
            })
            .await
            .map_err(|error| error.to_string()),
        )?
    }

    /// Returns the projected `GuideView` JSON object for `game_id`, or `null` when none exists.
    pub async fn guide_view(
        this: Instance<Self>,
        game_id: i64,
    ) -> Result<serde_json::Value, String> {
        let directory = this.with(|desktop| desktop.directory.clone());
        log_cmd_err(
            "guide_view",
            blocking(move || guide::guide_view(&directory, game_id))
                .await
                .map_err(|error| error.to_string()),
        )?
    }

    /// Imports a guide JSON file for `game_id` with mode `safe`, `allow_progress_loss`, or `reset_progress`.
    pub async fn guide_import(
        this: Instance<Self>,
        game_id: i64,
        path: String,
        mode: String,
    ) -> Result<serde_json::Value, String> {
        let directory = this.with(|desktop| desktop.directory.clone());
        let path = PathBuf::from(path);
        log_cmd_err(
            "guide_import",
            blocking(move || guide::guide_import(&directory, game_id, &path, &mode))
                .await
                .map_err(|error| error.to_string()),
        )?
    }

    /// Applies one `GuideChange` action JSON payload to `game_id`'s guide.
    pub async fn guide_change(
        this: Instance<Self>,
        game_id: i64,
        payload: serde_json::Value,
    ) -> Result<serde_json::Value, String> {
        let directory = this.with(|desktop| desktop.directory.clone());
        log_cmd_err(
            "guide_change",
            blocking(move || guide::guide_change(&directory, game_id, payload))
                .await
                .map_err(|error| error.to_string()),
        )?
    }
}

fn sync_drive_logged(directory: &Path) -> anyhow::Result<gl::DriveSync> {
    let sync = gl::sync_drive(directory)?;
    if let Some(guides) = sync.guides.as_ref() {
        let summary = guide::format_guide_sync_log(guides);
        if guides.skipped_corrupt > 0 || !guides.warnings.is_empty() {
            logs::warn("guide_sync", &summary);
            for warning in &guides.warnings {
                logs::warn("guide_sync", &format!("warning={warning}"));
            }
        } else {
            logs::info("guide_sync", &summary);
        }
    }
    Ok(sync)
}

fn anyhow_text(error: anyhow::Error) -> String {
    format!("{error:#}")
}

fn log_cmd_err_with<T>(
    command: &'static str,
    result: Result<T, String>,
    mut log_error: impl FnMut(&str),
) -> Result<T, String> {
    if let Err(error) = &result {
        log_error(&format!("命令失败 command={command} · {error}"));
    }
    result
}

fn log_cmd_err<T>(command: &'static str, result: Result<T, String>) -> Result<T, String> {
    log_cmd_err_with(command, result, |message| logs::error("desktop", message))
}

fn finish_run_with<T>(
    command: &'static str,
    result: Result<anyhow::Result<T>, impl std::fmt::Display>,
    mut log_error: impl FnMut(&str),
) -> Result<T, String> {
    match result {
        Ok(Ok(value)) => Ok(value),
        Ok(Err(error)) => {
            let text = anyhow_text(error);
            log_error(&format!("命令失败 command={command} · {text}"));
            Err(text)
        }
        Err(error) => {
            let text = error.to_string();
            log_error(&format!("命令异常 command={command} · {text}"));
            Err(text)
        }
    }
}

async fn run<T: Send + 'static>(
    command: &'static str,
    directory: PathBuf,
    operation: impl FnOnce(&Path) -> anyhow::Result<T> + Send + 'static,
) -> Result<T, String> {
    finish_run_with(command, blocking(move || operation(&directory)).await, |message| {
        logs::error("desktop", message);
    })
}

// Template exports kept until the UI tickets replace App.tsx.
// A component: `<Badge label="…" onPress={…} />`. The function's doc comment
// is the component's in TS, the fields' its props'.
/// The props of [`Badge`].
#[derive(Debug, Clone, PartialEq, Props)]
pub struct BadgeProps {
    /// The text.
    pub label: Prop<SharedString>,
}

/// The events of a [`Badge`].
#[derive(Debug, Clone, PartialEq, Event)]
pub enum BadgeEvent {
    /// The badge was pressed.
    Press,
}

/// A pill with a label; pressing it reports `onPress`.
#[component]
pub fn Badge(props: BadgeProps, cx: Scope<BadgeEvent>) -> impl IntoElement {
    view()
        .px_4()
        .py_2()
        .rounded_full()
        .bg(move || theme().primary)
        .active(|s| s.bg(move || theme().primary.opacity(0.9)))
        .on_press(move || cx.emit(BadgeEvent::Press))
        .child(text(props.label).text_color(move || theme().primary_foreground))
}

/// Text helpers.
#[module]
pub struct Format;

#[module]
impl Format {
    /// "once", "twice", "3 times".
    pub fn times(count: u32) -> String {
        match count {
            1 => "once".to_owned(),
            2 => "twice".to_owned(),
            n => format!("{n} times"),
        }
    }
}

/// A count kept in Rust.
#[class]
pub struct Counter {
    count: u32,
}

#[class]
impl Counter {
    /// A counter at 0.
    pub fn new() -> Self {
        Counter { count: 0 }
    }

    /// Adds one; the new count.
    pub fn increment(&mut self) -> u32 {
        self.count += 1;
        self.count
    }

    /// The count.
    #[getter]
    pub fn count(&self) -> u32 {
        self.count
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn core_types_convert_to_dtos() {
        let game = gl::Game {
            id: 7,
            title: "测试".into(),
            has_cover: true,
            installed: false,
        };
        let dto: Game = game.into();
        assert_eq!(dto.id, 7);
        assert!(dto.has_cover);
    }

    #[test]
    fn directory_edit_converts_to_core() {
        let edit = GameEdit {
            title: Some("名字".into()),
            executable: None,
            args: None,
            working_directory: Some(DirectoryEdit::Set { path: r"C:\game".into() }),
            save_directory: Some(DirectoryEdit::Clear),
            cover: None,
        }
        .into_core();
        assert!(matches!(edit.working_directory, Some(gl::DirectoryEdit::Set(_))));
        assert!(matches!(edit.save_directory, Some(gl::DirectoryEdit::Clear)));
    }

    #[test]
    fn screenshot_settings_convert_to_core_and_reject_invalid_keys() {
        let settings = ScreenshotSettings {
            enabled: true,
            key: 123,
            ctrl: true,
            alt: false,
            shift: false,
            root: r"C:\Shots".into(),
            sound: true,
        };
        let core = settings.into_core().unwrap();
        let back = ScreenshotSettings::from_core(&core).unwrap();
        assert!(back.enabled);
        assert_eq!(back.key, 123);
        assert!(back.ctrl);
        assert!(!back.alt);
        assert!(!back.shift);
        assert_eq!(back.root, r"C:\Shots");
        assert!(back.sound);

        let invalid = ScreenshotSettings {
            enabled: true,
            key: 300,
            ctrl: false,
            alt: false,
            shift: false,
            root: r"C:\Shots".into(),
            sound: true,
        };
        assert!(invalid.into_core().is_err());
    }

    #[test]
    fn save_status_and_drive_settings_map_paths_to_strings() {
        let status: SaveStatus = gl::SaveStatus {
            directory: Some(PathBuf::from(r"G:\Drive")),
            local_directory: Some(PathBuf::from(r"C:\Saves")),
            drive_configured: true,
            legacy_folder_id: Some("legacy-1".into()),
            latest_local: Some(gl::SaveVersion {
                id: "v1".into(),
                device: "PC".into(),
                created_unix_ms: 42,
            }),
            pending: 2,
            local_error: Some("local".into()),
            drive_error: None,
        }
        .into();
        assert_eq!(status.directory.as_deref(), Some(r"G:\Drive"));
        assert_eq!(status.local_directory.as_deref(), Some(r"C:\Saves"));
        assert!(status.drive_configured);
        assert_eq!(status.legacy_folder_id.as_deref(), Some("legacy-1"));
        assert_eq!(
            status.latest_local.as_ref().map(|v| v.id.as_str()),
            Some("v1")
        );
        assert_eq!(status.pending, 2);
        assert_eq!(status.local_error.as_deref(), Some("local"));
        assert!(status.drive_error.is_none());

        let drive: DriveSettings = gl::DriveSettings {
            root: Some(PathBuf::from(r"G:\Drive")),
            confirmed: true,
            candidate: Some(PathBuf::from(r"H:\Candidate")),
        }
        .into();
        assert_eq!(drive.root.as_deref(), Some(r"G:\Drive"));
        assert!(drive.confirmed);
        assert_eq!(drive.candidate.as_deref(), Some(r"H:\Candidate"));
    }

    #[test]
    fn finish_run_logs_nested_anyhow_chain_and_join_errors() {
        let mut logged = Vec::new();
        let nested = anyhow::anyhow!("底层原因").context("外层上下文");
        let err = finish_run_with::<()>("launch_game", Ok::<_, String>(Err(nested)), |line| {
            logged.push(line.to_owned());
        })
        .unwrap_err();
        assert_eq!(err, "外层上下文: 底层原因");
        assert_eq!(logged, vec!["命令失败 command=launch_game · 外层上下文: 底层原因"]);

        logged.clear();
        let join_err = finish_run_with::<()>("save_snapshot", Err("worker panicked"), |line| {
            logged.push(line.to_owned());
        })
        .unwrap_err();
        assert_eq!(join_err, "worker panicked");
        assert_eq!(logged, vec!["命令异常 command=save_snapshot · worker panicked"]);

        logged.clear();
        let ok = finish_run_with("games", Ok::<_, String>(Ok(42)), |line| {
            logged.push(line.to_owned());
        })
        .unwrap();
        assert_eq!(ok, 42);
        assert!(logged.is_empty());
    }

    #[test]
    fn log_cmd_err_logs_only_failures() {
        let mut logged = Vec::new();
        let ok = log_cmd_err_with("games", Ok("ok"), |line| {
            logged.push(line.to_owned());
        })
        .unwrap();
        assert_eq!(ok, "ok");
        assert!(logged.is_empty());

        let err = log_cmd_err_with::<()>("open_logs", Err("拒绝访问".to_owned()), |line| {
            logged.push(line.to_owned());
        })
        .unwrap_err();
        assert_eq!(err, "拒绝访问");
        assert_eq!(logged, vec!["命令失败 command=open_logs · 拒绝访问"]);
    }
}
