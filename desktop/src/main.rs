#![windows_subsystem = "windows"]

mod cheats;
mod logs;
mod online_covers;
mod reference;
mod updates;

use game_launcher::{
    screenshots,
    CoverEdit, DriveSettings, DriveSync, EntryDetails, Game, GameEdit, GameOverview, Installation,
    InstallationChoice, LaunchChoice, LaunchOutcome, Library, PlayStats, RestoreSelection,
    SaveSource, SaveStatus, SaveVersion, associate_game, configure_save_sync, cover_content_type,
    ToolRequest, data_dir, launch_with_tool, list_save_versions, restore_and_launch,
    save_status as read_save_status, snapshot_game, sync_drive,
};
use online_covers::{GameSave, OnlineCover, resolve_selection};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::Instant;
use tauri::http::{Response, StatusCode};
use tauri::{Manager, State, WebviewWindow};
use tauri_plugin_dialog::DialogExt;

struct Desktop {
    library: Mutex<Library>,
    directory: PathBuf,
    cli: PathBuf,
    startup: Option<StartupMeasurement>,
}

struct StartupMeasurement {
    file: PathBuf,
    started: Instant,
    database_ms: f64,
    window_ms: OnceLock<f64>,
    cover_requests: AtomicUsize,
}

impl StartupMeasurement {
    fn elapsed_ms(&self) -> f64 {
        self.started.elapsed().as_secs_f64() * 1000.0
    }
}

#[derive(Deserialize, Serialize)]
struct FrontendStartup {
    library_ipc_ms: f64,
    render_ms: f64,
    covers_ms: f64,
    paint_ms: f64,
}

#[derive(Serialize)]
struct GameLibrary<T> {
    entries: Vec<T>,
    measure_startup: bool,
}

#[tauri::command]
fn games(
    state: State<'_, Desktop>,
    archived: Option<bool>,
    recent: Option<bool>,
) -> Result<GameLibrary<Game>, String> {
    let library = state.library.lock().map_err(|error| error.to_string())?;
    let entries = library
        .browse(archived.unwrap_or_default(), recent.unwrap_or_default())
        .map_err(|error| error.to_string())?;
    Ok(GameLibrary {
        entries,
        measure_startup: state.startup.is_some(),
    })
}

#[tauri::command]
fn library_overview(
    state: State<'_, Desktop>,
    archived: bool,
) -> Result<GameLibrary<GameOverview>, String> {
    let library = state.library.lock().map_err(|error| error.to_string())?;
    let entries = library
        .browse_overview(archived)
        .map_err(|error| format!("{error:#}"))?;
    Ok(GameLibrary {
        entries,
        measure_startup: state.startup.is_some(),
    })
}

#[tauri::command]
async fn add_game(
    state: State<'_, Desktop>,
    title: String,
    installation: Installation,
    cover: Option<PathBuf>,
    online_cover: Option<OnlineCover>,
) -> Result<GameSave, String> {
    let (cover, cover_warning) =
        match resolve_selection(online_cover, cover.map(CoverEdit::Set)).await {
            Ok(selection) => selection,
            Err(result) => return Ok(result),
        };
    let game = run_operation("add_game", state.directory.clone(), move |directory| {
        Library::open(directory)?.add_with_cover(title, installation, cover)
    })
    .await?;
    Ok(GameSave::Saved {
        game,
        cover_warning,
    })
}

#[tauri::command]
fn game_details(state: State<'_, Desktop>, id: i64) -> Result<EntryDetails, String> {
    state
        .library
        .lock()
        .map_err(|error| error.to_string())?
        .entry_details(id)
        .map_err(|error| format!("{error:#}"))
}

#[tauri::command]
async fn edit_game(
    state: State<'_, Desktop>,
    id: i64,
    mut edit: GameEdit,
    online_cover: Option<OnlineCover>,
) -> Result<GameSave, String> {
    let (cover, cover_warning) = match resolve_selection(online_cover, edit.cover.take()).await {
        Ok(selection) => selection,
        Err(result) => return Ok(result),
    };
    edit.cover = cover;
    let game = run_operation("edit_game", state.directory.clone(), move |directory| {
        Library::open(directory)?.edit(id, edit)
    })
    .await?;
    Ok(GameSave::Saved {
        game,
        cover_warning,
    })
}

#[tauri::command]
async fn set_archived(state: State<'_, Desktop>, id: i64, archived: bool) -> Result<(), String> {
    run_operation("set_archived", state.directory.clone(), move |directory| {
        Library::open(directory)?.set_archived(id, archived)
    })
    .await
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum PathKind {
    Screenshots,
    Executable,
    WorkingDirectory,
    DriveRoot,
    LegacySaveDirectory,
    SaveDirectory,
    Cover,
    CheatFile,
    CheatFolder,
    CheatEngine,
    /// Where a migration export is written.
    CheatExport,
    /// A migration export folder to import.
    CheatMigration,
}

#[tauri::command]
async fn choose_path(window: WebviewWindow, kind: PathKind) -> Result<Option<PathBuf>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let dialog = window.dialog().file().set_parent(&window);
        let selected = match kind {
            PathKind::Screenshots => dialog.set_title("选择截图保存位置").blocking_pick_folder(),
            PathKind::Executable => dialog
                .set_title("选择游戏程序")
                .add_filter("游戏程序", &["exe"])
                .blocking_pick_file(),
            PathKind::WorkingDirectory => dialog.set_title("选择工作目录").blocking_pick_folder(),
            PathKind::DriveRoot => dialog
                .set_title("选择「我的云端硬盘」")
                .blocking_pick_folder(),
            PathKind::LegacySaveDirectory => dialog
                .set_title("选择旧版 Drive 存档目录")
                .blocking_pick_folder(),
            PathKind::SaveDirectory => dialog.set_title("选择存档位置").blocking_pick_folder(),
            PathKind::Cover => dialog
                .set_title("选择游戏封面")
                .add_filter("JPEG 或 PNG 封面", &["jpg", "jpeg", "png"])
                .blocking_pick_file(),
            PathKind::CheatFile => dialog
                .set_title("选择金手指文件")
                .add_filter(
                    "CT、Trainer、ZIP、文本、清单或网址",
                    &["ct", "exe", "zip", "txt", "json", "url"],
                )
                .blocking_pick_file(),
            PathKind::CheatFolder => dialog.set_title("选择金手指目录").blocking_pick_folder(),
            PathKind::CheatEngine => dialog
                .set_title("选择 Cheat Engine 程序")
                .add_filter("Cheat Engine", &["exe"])
                .blocking_pick_file(),
            PathKind::CheatExport => dialog.set_title("选择导出位置").blocking_pick_folder(),
            PathKind::CheatMigration => dialog
                .set_title("选择金手指迁移导出目录")
                .blocking_pick_folder(),
        };
        selected
            .map(|path| path.into_path().map_err(|error| error.to_string()))
            .transpose()
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn screenshot_settings(state: State<'_, Desktop>) -> Result<screenshots::Settings, String> {
    run_operation("screenshot_settings", state.directory.clone(), screenshots::Settings::load).await
}

#[tauri::command]
async fn save_screenshot_settings(
    state: State<'_, Desktop>,
    settings: screenshots::Settings,
) -> Result<(), String> {
    run_operation("save_screenshot_settings", state.directory.clone(), move |data| settings.save(data)).await
}

#[tauri::command]
async fn open_screenshots(state: State<'_, Desktop>, id: i64) -> Result<(), String> {
    run_operation("open_screenshots", state.directory.clone(), move |data| -> anyhow::Result<()> {
        let folder = screenshots::folder(data, id)?;
        std::process::Command::new("explorer.exe").arg(folder).spawn()?;
        Ok(())
    }).await
}

#[tauri::command]
async fn drive_settings(state: State<'_, Desktop>) -> Result<DriveSettings, String> {
    run_operation("drive_settings", state.directory.clone(), |directory| {
        Library::open(directory)?.drive_settings()
    })
    .await
}

#[tauri::command]
async fn drive_configure(
    state: State<'_, Desktop>,
    root: Option<PathBuf>,
) -> Result<DriveSync, String> {
    run_operation("drive_configure", state.directory.clone(), move |directory| {
        Library::open(directory)?.configure_drive(root)?;
        sync_drive(directory)
    })
    .await
}

#[tauri::command]
async fn drive_sync(state: State<'_, Desktop>) -> Result<DriveSync, String> {
    run_operation("drive_sync", state.directory.clone(), sync_drive).await
}

#[tauri::command]
async fn link_game(
    state: State<'_, Desktop>,
    source: i64,
    target: i64,
    choice: Option<InstallationChoice>,
) -> Result<DriveSync, String> {
    run_operation("link_game", state.directory.clone(), move |directory| {
        associate_game(directory, source, target, choice)?;
        sync_drive(directory)
    })
    .await
}

#[tauri::command]
async fn launch_game(
    state: State<'_, Desktop>,
    id: i64,
    choice: Option<LaunchChoice>,
    tool: Option<ToolRequest>,
) -> Result<LaunchOutcome, String> {
    let cli = state.cli.clone();
    run_operation("launch_game", state.directory.clone(), move |directory| {
        launch_with_tool(
            &cli,
            directory,
            id,
            &choice.unwrap_or(LaunchChoice::Automatic),
            tool.as_ref(),
        )
    })
    .await
}

async fn run_operation<T: Send + 'static, E: std::fmt::Display + Send + 'static>(
    command: &'static str,
    directory: PathBuf,
    operation: impl FnOnce(&Path) -> Result<T, E> + Send + 'static,
) -> Result<T, String> {
    let result = tauri::async_runtime::spawn_blocking(move || operation(&directory)).await;
    match result {
        Ok(Ok(value)) => {
            log::debug!(target: "desktop", "命令 {command} 完成");
            Ok(value)
        }
        Ok(Err(error)) => {
            let text = format!("{error:#}");
            log::error!(target: "desktop", "命令 {command} 失败 · {text}");
            Err(text)
        }
        Err(error) => {
            let text = error.to_string();
            log::error!(target: "desktop", "命令 {command} 中断 · {text}");
            Err(text)
        }
    }
}

#[tauri::command]
async fn save_status(state: State<'_, Desktop>, id: i64) -> Result<SaveStatus, String> {
    run_operation("save_status", state.directory.clone(), move |directory| {
        read_save_status(directory, id)
    })
    .await
}

#[tauri::command]
async fn save_legacy_folder(
    state: State<'_, Desktop>,
    id: i64,
    folder: PathBuf,
) -> Result<DriveSync, String> {
    run_operation("save_legacy_folder", state.directory.clone(), move |directory| {
        configure_save_sync(directory, id, Some(folder))?;
        sync_drive(directory)
    })
    .await
}

#[tauri::command]
async fn save_versions(
    state: State<'_, Desktop>,
    id: i64,
    source: SaveSource,
) -> Result<Vec<SaveVersion>, String> {
    run_operation("save_versions", state.directory.clone(), move |directory| {
        list_save_versions(directory, id, source)
    })
    .await
}

#[tauri::command]
async fn save_snapshot(state: State<'_, Desktop>, id: i64) -> Result<SaveVersion, String> {
    run_operation("save_snapshot", state.directory.clone(), move |directory| {
        snapshot_game(directory, id)
    })
    .await
}

#[tauri::command]
async fn save_restore_launch(
    state: State<'_, Desktop>,
    id: i64,
    selection: RestoreSelection,
) -> Result<(), String> {
    let cli = state.cli.clone();
    run_operation("save_restore_launch", state.directory.clone(), move |directory| {
        restore_and_launch(&cli, directory, id, &selection).map(|_| ())
    })
    .await
}

#[tauri::command]
fn play_stats(state: State<'_, Desktop>, id: i64) -> Result<PlayStats, String> {
    state
        .library
        .lock()
        .map_err(|error| error.to_string())?
        .play_stats(id)
        .map_err(|error| format!("{error:#}"))
}

#[tauri::command]
fn library_ready(
    state: State<'_, Desktop>,
    entries: usize,
    covered_entries: usize,
    visible_covers: usize,
    decoded_covers: usize,
    frontend: FrontendStartup,
) -> Result<(), String> {
    if let Some(startup) = &state.startup {
        let metrics = serde_json::json!({
            "native_ms": startup.elapsed_ms(),
            "database_ms": startup.database_ms,
            "window_ms": startup.window_ms.get(),
            "cover_requests": startup.cover_requests.load(Ordering::Relaxed),
            "frontend": frontend,
            "entries": entries,
            "covered_entries": covered_entries,
            "visible_covers": visible_covers,
            "decoded_covers": decoded_covers,
        });
        std::fs::write(&startup.file, metrics.to_string()).map_err(|error| error.to_string())?;
    }
    Ok(())
}

#[cfg(windows)]
fn set_window_corner_preference(window: &WebviewWindow) {
    use windows_sys::Win32::Graphics::Dwm::{
        DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND, DwmSetWindowAttribute,
    };

    if let Ok(hwnd) = window.hwnd() {
        // Windows 11 owns the clipping and keeps maximized and snapped windows square.
        // Older versions do not support this attribute.
        let preference = DWMWCP_ROUND;
        // SAFETY: The live HWND and pointer to the preference are valid for this call.
        let _ = unsafe {
            DwmSetWindowAttribute(
                hwnd.0,
                DWMWA_WINDOW_CORNER_PREFERENCE as u32,
                std::ptr::from_ref(&preference).cast(),
                std::mem::size_of_val(&preference) as u32,
            )
        };
    }
}

fn main() {
    let started = Instant::now();
    logs::hook();
    let directory = data_dir().expect("Find the game library directory");
    logs::init(&directory);
    let updates = updates::Updates::open(&directory).expect("Acquire launcher lock");
    let library = Library::open(&directory).expect("Open the game library");
    let database_ms = started.elapsed().as_secs_f64() * 1000.0;
    let cli = std::env::current_exe()
        .expect("Find the desktop executable")
        .with_file_name("game-launcher.exe");
    let startup = std::env::var_os("GAME_LAUNCHER_READY_FILE").map(|file| StartupMeasurement {
        file: PathBuf::from(file),
        started,
        database_ms,
        window_ms: OnceLock::new(),
        cover_requests: AtomicUsize::new(0),
    });
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(updates)
        .manage(Desktop {
            library: Mutex::new(library),
            directory,
            cli,
            startup,
        })
        .setup(|app| {
            #[cfg(windows)]
            if let Some(window) = app.get_webview_window("main") {
                set_window_corner_preference(&window);
            }

            if let Some(startup) = &app.state::<Desktop>().startup {
                let _ = startup.window_ms.set(startup.elapsed_ms());
            }
            let data = app.state::<Desktop>().directory.clone();
            reference::setup(app.handle(), data);
            Ok(())
        })
        .on_window_event(|window, event| {
            // The hidden reference window would otherwise keep the launcher running.
            if window.label() == "main" && matches!(event, tauri::WindowEvent::Destroyed) {
                window.app_handle().exit(0);
            }
        })
        .register_uri_scheme_protocol("cover", |context, request| {
            let state = context.app_handle().state::<Desktop>();
            if let Some(startup) = &state.startup {
                startup.cover_requests.fetch_add(1, Ordering::Relaxed);
            }
            let cover = request
                .uri()
                .path()
                .trim_start_matches('/')
                .parse::<i64>()
                .ok()
                .and_then(|id| state.library.lock().ok()?.cover(id).ok().flatten())
                .and_then(|bytes| Some((cover_content_type(&bytes)?, bytes)));
            match cover {
                Some((content_type, bytes)) => Response::builder()
                    .header("Content-Type", content_type)
                    .header("Cache-Control", "no-store")
                    .header("X-Content-Type-Options", "nosniff")
                    .body(bytes),
                None => Response::builder()
                    .status(StatusCode::NOT_FOUND)
                    .header("Cache-Control", "no-store")
                    .body(Vec::new()),
            }
            .expect("Build cover response")
        })
        .invoke_handler(tauri::generate_handler![
            games,
            library_overview,
            cheats::cheat_catalog,
            cheats::cheat_prompts,
            cheats::agent_settings,
            cheats::save_agent_settings,
            cheats::detect_agents,
            cheats::agent_prepare,
            cheats::agent_view,
            cheats::agent_start,
            cheats::agent_cancel,
            cheats::agent_discard,
            cheats::agent_open,
            cheats::change_cheat,
            cheats::inspect_cheat,
            cheats::preview_cheat,
            cheats::import_cheat,
            cheats::cheat_engine_status,
            cheats::choose_cheat_engine,
            cheats::open_cheat_engine_site,
            cheats::review_cheat_trust,
            cheats::confirm_cheat_trust,
            cheats::revoke_cheat_trust,
            cheats::check_cheat_tool,
            cheats::cheat_plan,
            cheats::set_cheat_preference,
            cheats::open_cheat_tool,
            cheats::cheat_history,
            cheats::export_cheats,
            cheats::import_cheat_export,
            reference::reference_open,
            reference::reference_follow,
            reference::reference_choose,
            reference::reference_hide,
            reference::reference_state,
            reference::reference_sheet,
            reference::reference_games,
            reference::reference_configure,
            add_game,
            game_details,
            edit_game,
            online_covers::cover_configured,
            online_covers::configure_cover_key,
            online_covers::open_cover_key_page,
            online_covers::search_cover_games,
            online_covers::cover_grids,
            set_archived,
            drive_settings,
            screenshot_settings,
            save_screenshot_settings,
            open_screenshots,
            drive_configure,
            drive_sync,
            link_game,
            choose_path,
            launch_game,
            save_status,
            save_legacy_folder,
            save_versions,
            save_snapshot,
            save_restore_launch,
            play_stats,
            updates::update_start,
            updates::check_update,
            updates::update_progress,
            updates::install_update,
            updates::release_page,
            logs::log_settings,
            logs::save_log_level,
            logs::open_logs,
            logs::ui_log,
            library_ready
        ])
        .build(tauri::generate_context!())
        .expect("Build the desktop game launcher")
        .run(|app, event| {
            if let tauri::RunEvent::Exit = event {
                log::info!(target: "desktop", "退出");
                if let Some(reference) = app.try_state::<reference::Reference>()
                    && let Err(error) = reference.persist()
                {
                    log::warn!(target: "reference", "速查窗口状态未保存 · {error:#}");
                }
            }
        });
}
