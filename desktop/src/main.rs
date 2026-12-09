#![windows_subsystem = "windows"]

use game_launcher::{Game, Library, data_dir, launch};
use serde::Serialize;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::Instant;
use tauri::http::{Response, StatusCode};
use tauri::{Manager, State};

struct Desktop {
    library: Mutex<Library>,
    directory: PathBuf,
    cli: PathBuf,
    started: Instant,
    ready_file: Option<PathBuf>,
}

#[derive(Serialize)]
struct GameLibrary {
    entries: Vec<Game>,
    measure_startup: bool,
}

#[tauri::command]
fn games(state: State<'_, Desktop>) -> Result<GameLibrary, String> {
    let entries = state
        .library
        .lock()
        .map_err(|error| error.to_string())?
        .games()
        .map_err(|error| error.to_string())?;
    Ok(GameLibrary {
        entries,
        measure_startup: state.ready_file.is_some(),
    })
}

#[tauri::command]
async fn launch_game(state: State<'_, Desktop>, id: i64) -> Result<(), String> {
    let directory = state.directory.clone();
    let cli = state.cli.clone();
    tauri::async_runtime::spawn_blocking(move || {
        launch(&cli, &directory, id)
            .map(|_| ())
            .map_err(|error| format!("{error:#}"))
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
fn library_ready(
    state: State<'_, Desktop>,
    entries: usize,
    covered_entries: usize,
    visible_covers: usize,
    decoded_covers: usize,
) -> Result<(), String> {
    if let Some(file) = &state.ready_file {
        let metrics = serde_json::json!({
            "native_ms": state.started.elapsed().as_secs_f64() * 1000.0,
            "entries": entries,
            "covered_entries": covered_entries,
            "visible_covers": visible_covers,
            "decoded_covers": decoded_covers,
        });
        std::fs::write(file, metrics.to_string()).map_err(|error| error.to_string())?;
    }
    Ok(())
}

fn main() {
    let started = Instant::now();
    let directory = data_dir().expect("Find the game library directory");
    let library = Library::open(&directory).expect("Open the game library");
    let cli = std::env::current_exe()
        .expect("Find the desktop executable")
        .with_file_name("game-launcher.exe");
    let ready_file = std::env::var_os("GAME_LAUNCHER_READY_FILE").map(PathBuf::from);
    tauri::Builder::default()
        .manage(Desktop {
            library: Mutex::new(library),
            directory,
            cli,
            started,
            ready_file,
        })
        .register_uri_scheme_protocol("cover", |context, request| {
            let state = context.app_handle().state::<Desktop>();
            let cover = request
                .uri()
                .path()
                .trim_start_matches('/')
                .parse::<i64>()
                .ok()
                .and_then(|id| state.library.lock().ok()?.cover(id).ok().flatten());
            match cover {
                Some(bytes) => Response::builder()
                    .header("Content-Type", "image/jpeg")
                    .header("X-Content-Type-Options", "nosniff")
                    .body(bytes),
                None => Response::builder()
                    .status(StatusCode::NOT_FOUND)
                    .body(Vec::new()),
            }
            .expect("Build cover response")
        })
        .invoke_handler(tauri::generate_handler![games, launch_game, library_ready])
        .run(tauri::generate_context!())
        .expect("Run the desktop game launcher");
}
