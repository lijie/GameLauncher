#![windows_subsystem = "windows"]

use game_launcher::{
    DriveSettings, DriveSync, EntryDetails, Game, GameEdit, Installation, InstallationChoice,
    LaunchChoice, LaunchOutcome, Library, PlayStats, RestoreSelection, SaveSource, SaveStatus,
    SaveVersion, associate_game, configure_save_sync, cover_content_type, data_dir,
    launch_with_choice, list_save_versions, restore_and_launch, save_status as read_save_status,
    snapshot_game, sync_drive,
};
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
struct GameLibrary {
    entries: Vec<Game>,
    measure_startup: bool,
}

#[tauri::command]
fn games(
    state: State<'_, Desktop>,
    archived: Option<bool>,
    recent: Option<bool>,
) -> Result<GameLibrary, String> {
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
async fn add_game(
    state: State<'_, Desktop>,
    title: String,
    installation: Installation,
    cover: Option<PathBuf>,
) -> Result<Game, String> {
    run_operation(state.directory.clone(), move |directory| {
        Library::open(directory)?.add(title, installation, cover.as_deref())
    })
    .await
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
async fn edit_game(state: State<'_, Desktop>, id: i64, edit: GameEdit) -> Result<Game, String> {
    run_operation(state.directory.clone(), move |directory| {
        Library::open(directory)?.edit(id, edit)
    })
    .await
}

#[tauri::command]
async fn set_archived(state: State<'_, Desktop>, id: i64, archived: bool) -> Result<(), String> {
    run_operation(state.directory.clone(), move |directory| {
        Library::open(directory)?.set_archived(id, archived)
    })
    .await
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum PathKind {
    Executable,
    WorkingDirectory,
    DriveRoot,
    LegacySaveDirectory,
    SaveDirectory,
    Cover,
}

#[tauri::command]
async fn choose_path(window: WebviewWindow, kind: PathKind) -> Result<Option<PathBuf>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let dialog = window.dialog().file().set_parent(&window);
        let selected = match kind {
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
        };
        selected
            .map(|path| path.into_path().map_err(|error| error.to_string()))
            .transpose()
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn drive_settings(state: State<'_, Desktop>) -> Result<DriveSettings, String> {
    run_operation(state.directory.clone(), |directory| {
        Library::open(directory)?.drive_settings()
    })
    .await
}

#[tauri::command]
async fn drive_configure(
    state: State<'_, Desktop>,
    root: Option<PathBuf>,
) -> Result<DriveSync, String> {
    run_operation(state.directory.clone(), move |directory| {
        Library::open(directory)?.configure_drive(root)?;
        sync_drive(directory)
    })
    .await
}

#[tauri::command]
async fn drive_sync(state: State<'_, Desktop>) -> Result<DriveSync, String> {
    run_operation(state.directory.clone(), sync_drive).await
}

#[tauri::command]
async fn link_game(
    state: State<'_, Desktop>,
    source: i64,
    target: i64,
    choice: Option<InstallationChoice>,
) -> Result<DriveSync, String> {
    run_operation(state.directory.clone(), move |directory| {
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
) -> Result<LaunchOutcome, String> {
    let cli = state.cli.clone();
    run_operation(state.directory.clone(), move |directory| {
        launch_with_choice(
            &cli,
            directory,
            id,
            &choice.unwrap_or(LaunchChoice::Automatic),
        )
    })
    .await
}

async fn run_operation<T: Send + 'static, E: std::fmt::Display>(
    directory: PathBuf,
    operation: impl FnOnce(&Path) -> Result<T, E> + Send + 'static,
) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(move || {
        operation(&directory).map_err(|error| format!("{error:#}"))
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn save_status(state: State<'_, Desktop>, id: i64) -> Result<SaveStatus, String> {
    run_operation(state.directory.clone(), move |directory| {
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
    run_operation(state.directory.clone(), move |directory| {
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
    run_operation(state.directory.clone(), move |directory| {
        list_save_versions(directory, id, source)
    })
    .await
}

#[tauri::command]
async fn save_snapshot(state: State<'_, Desktop>, id: i64) -> Result<SaveVersion, String> {
    run_operation(state.directory.clone(), move |directory| {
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
    run_operation(state.directory.clone(), move |directory| {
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

fn main() {
    let started = Instant::now();
    let directory = data_dir().expect("Find the game library directory");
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
        .manage(Desktop {
            library: Mutex::new(library),
            directory,
            cli,
            startup,
        })
        .setup(|app| {
            if let Some(startup) = &app.state::<Desktop>().startup {
                let _ = startup.window_ms.set(startup.elapsed_ms());
            }
            Ok(())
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
            add_game,
            game_details,
            edit_game,
            set_archived,
            drive_settings,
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
            library_ready
        ])
        .run(tauri::generate_context!())
        .expect("Run the desktop game launcher");
}
