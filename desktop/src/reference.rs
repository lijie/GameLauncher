//! The reference window and its global toggle key. What it shows and where it goes are decided
//! in `game_launcher::reference`; this module only drives the Tauri window and Win32.
//!
//! The window is a plain always-on-top window: nothing is injected into the game. The toggle key
//! shows it without taking focus away from the game, and every show re-checks that the window is
//! on a connected monitor, so unplugging a second screen never strands it.

use super::Desktop;
use game_launcher::reference::{self, Layout, Rect, Sheet, Shortcut};
use serde::Serialize;
use std::{
    path::PathBuf,
    sync::{
        Mutex, MutexGuard, PoisonError, mpsc,
        atomic::{AtomicU64, Ordering},
    },
    thread,
    time::Duration,
};
use tauri::{
    AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, State, WebviewUrl, WebviewWindow,
    WebviewWindowBuilder, WindowEvent,
};

const LABEL: &str = "reference";
/// Logical size on first open.
const SIZE: (f64, f64) = (420.0, 640.0);

pub(super) struct Reference {
    data: PathBuf,
    layout: Mutex<Layout>,
    hotkey: Hotkey,
    /// Why the saved toggle key is not active, shown in the window until the player fixes it.
    hotkey_error: Mutex<Option<String>>,
    /// Whether a Direct3D exclusive fullscreen game was in front when the key last showed it.
    fullscreen: Mutex<bool>,
    /// Held while the window is created, so the key and the launcher never build it twice.
    creating: Mutex<()>,
    /// Bumped on every move; a move is written once the window has rested.
    moves: AtomicU64,
}

/// The guarded values stay consistent even if a holder panicked, so keep using them rather than
/// overwriting the saved layout with defaults.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Reference {
    fn layout(&self) -> Layout {
        lock(&self.layout).clone()
    }

    fn update(&self, change: impl FnOnce(&mut Layout)) {
        change(&mut lock(&self.layout));
    }

    pub(super) fn persist(&self) -> Result<(), String> {
        self.layout().save(&self.data).map_err(|e| format!("{e:#}"))
    }
}

/// Manages the state, then registers the saved toggle key, so a press always finds the state.
pub(super) fn setup(app: &AppHandle, data: PathBuf) {
    let layout = Layout::load(&data);
    let shortcut = layout.shortcut;
    let handle = app.clone();
    let hotkey = Hotkey::spawn(move || {
        let handle = handle.clone();
        tauri::async_runtime::spawn_blocking(move || {
            if let Err(error) = toggle(&handle) {
                log::warn!(target: "reference", "速查窗口切换失败 · {error:#}");
            }
        });
    });
    app.manage(Reference {
        data,
        layout: Mutex::new(layout),
        hotkey,
        hotkey_error: Mutex::new(None),
        fullscreen: Mutex::new(false),
        creating: Mutex::new(()),
        moves: AtomicU64::new(0),
    });
    let state = app.state::<Reference>();
    if let Some(shortcut) = shortcut {
        let registered = shortcut
            .check(&state.data)
            .map_err(|e| format!("{e:#}"))
            .and_then(|()| state.hotkey.set(Some(shortcut)));
        *lock(&state.hotkey_error) = registered.err();
    }
}

fn toggle(app: &AppHandle) -> tauri::Result<()> {
    if let Some(window) = app.get_webview_window(LABEL)
        && window.is_visible()?
        && !window.is_minimized()?
    {
        return hide(app, &window);
    }
    let fullscreen = exclusive_fullscreen();
    show(app, false)?;
    report_fullscreen(app, fullscreen)
}

/// Remembers and tells the window whether the game in front is exclusive fullscreen.
fn report_fullscreen(app: &AppHandle, fullscreen: bool) -> tauri::Result<()> {
    *lock(&app.state::<Reference>().fullscreen) = fullscreen;
    app.emit_to(LABEL, "reference-fullscreen", fullscreen)
}

fn hide(app: &AppHandle, window: &WebviewWindow) -> tauri::Result<()> {
    remember(app, window);
    window.hide()?;
    if let Err(error) = app.state::<Reference>().persist() {
        log::warn!(target: "reference", "速查窗口状态未保存 · {error:#}");
    }
    Ok(())
}

/// The window, created hidden on first use.
fn window(app: &AppHandle) -> tauri::Result<WebviewWindow> {
    let state = app.state::<Reference>();
    let _creating = lock(&state.creating);
    if let Some(window) = app.get_webview_window(LABEL) {
        return Ok(window);
    }
    let layout = state.layout();
    let window = WebviewWindowBuilder::new(app, LABEL, WebviewUrl::App("reference.html".into()))
        .title("金手指速查")
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .always_on_top(layout.on_top)
        .min_inner_size(260.0, 160.0)
        .inner_size(SIZE.0, SIZE.1)
        .visible(false)
        .build()?;
    super::set_window_corner_preference(&window);
    let handle = app.clone();
    let events = window.clone();
    window.on_window_event(move |event| match event {
        WindowEvent::Moved(_) | WindowEvent::Resized(_) => {
            remember(&handle, &events);
            persist_when_still(&handle);
        }
        WindowEvent::CloseRequested { api, .. } => {
            api.prevent_close();
            if let Err(error) = hide(&handle, &events) {
                log::warn!(target: "reference", "关闭速查窗口失败 · {error:#}");
            }
        }
        _ => {}
    });
    Ok(window)
}

/// Keeps the current place in memory. A minimized window reports a meaningless place.
fn remember(app: &AppHandle, window: &WebviewWindow) {
    if window.is_minimized().unwrap_or(true) || !window.is_visible().unwrap_or(false) {
        return;
    }
    let (Ok(position), Ok(size)) = (window.outer_position(), window.inner_size()) else {
        return;
    };
    if size.width == 0 || size.height == 0 {
        return;
    }
    app.state::<Reference>().update(|layout| {
        layout.rect = Some(Rect {
            x: position.x,
            y: position.y,
            width: size.width,
            height: size.height,
        });
    });
}

/// Writes the place once the window has stayed still for a moment, so a crash keeps the last
/// place without writing a file per pixel of a drag.
fn persist_when_still(app: &AppHandle) {
    let generation = app.state::<Reference>().moves.fetch_add(1, Ordering::Relaxed) + 1;
    let handle = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        thread::sleep(Duration::from_millis(600));
        let state = handle.state::<Reference>();
        if state.moves.load(Ordering::Relaxed) == generation {
            if let Err(error) = state.persist() {
                log::warn!(target: "reference", "速查窗口状态未保存 · {error:#}");
            }
        }
    });
}

/// Puts the window on a connected monitor: its saved place if still reachable, otherwise the
/// primary monitor.
fn place(app: &AppHandle, window: &WebviewWindow) -> tauri::Result<()> {
    let primary = window.primary_monitor()?;
    let mut monitors: Vec<Rect> = primary
        .iter()
        .chain(window.available_monitors()?.iter().filter(|m| {
            primary
                .as_ref()
                .is_none_or(|p| p.position() != m.position() || p.size() != m.size())
        }))
        .map(|m| {
            let area = m.work_area();
            Rect {
                x: area.position.x,
                y: area.position.y,
                width: area.size.width,
                height: area.size.height,
            }
        })
        .collect();
    monitors.dedup();
    let scale = primary.as_ref().map_or(1.0, |m| m.scale_factor());
    let size = ((SIZE.0 * scale) as u32, (SIZE.1 * scale) as u32);
    let saved = app.state::<Reference>().layout().rect;
    let rect = reference::recover(saved, size, &monitors);
    window.set_position(PhysicalPosition::new(rect.x, rect.y))?;
    window.set_size(PhysicalSize::new(rect.width, rect.height))?;
    Ok(())
}

/// `focus` is for a show the player asked for from the launcher. The toggle key never takes
/// focus from the game, which some games answer by minimising.
fn show(app: &AppHandle, focus: bool) -> tauri::Result<WebviewWindow> {
    let window = window(app)?;
    window.set_always_on_top(app.state::<Reference>().layout().on_top)?;
    if window.is_minimized()? {
        window.unminimize()?;
    }
    place(app, &window)?;
    if focus {
        window.show()?;
        window.set_focus()?;
    } else {
        show_without_focus(&window);
    }
    Ok(window)
}

fn show_without_focus(window: &WebviewWindow) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{SW_SHOWNOACTIVATE, ShowWindow};
    match window.hwnd() {
        // SAFETY: the HWND belongs to the live reference window.
        Ok(hwnd) => unsafe {
            ShowWindow(hwnd.0, SW_SHOWNOACTIVATE);
        },
        Err(_) => {
            if let Err(error) = window.show() {
                log::warn!(target: "reference", "显示速查窗口失败 · {error}");
            }
        }
    }
}

/// Whether the foreground app runs Direct3D exclusive fullscreen, which covers every ordinary
/// window including this one.
fn exclusive_fullscreen() -> bool {
    use windows_sys::Win32::UI::Shell::{QUNS_RUNNING_D3D_FULL_SCREEN, SHQueryUserNotificationState};
    let mut state = 0;
    // SAFETY: `state` is a valid out pointer for the duration of the call.
    let result = unsafe { SHQueryUserNotificationState(&mut state) };
    result == 0 && state == QUNS_RUNNING_D3D_FULL_SCREEN
}

/// A Win32 hotkey owned by one thread, which receives `WM_HOTKEY` in its message queue.
/// `RegisterHotKey` fails when another program already holds the key, which is how a conflict
/// is found and reported.
struct Hotkey {
    thread: u32,
    requests: mpsc::Sender<(Option<Shortcut>, mpsc::Sender<Result<(), String>>)>,
}

const HOTKEY_ID: i32 = 1;

impl Hotkey {
    fn spawn(on_press: impl Fn() + Send + 'static) -> Self {
        use windows_sys::Win32::{
            System::Threading::GetCurrentThreadId,
            UI::{
                Input::KeyboardAndMouse::UnregisterHotKey,
                WindowsAndMessaging::{GetMessageW, MSG, PM_NOREMOVE, PeekMessageW, WM_APP, WM_HOTKEY, WM_USER},
            },
        };
        let (requests, received) =
            mpsc::channel::<(Option<Shortcut>, mpsc::Sender<Result<(), String>>)>();
        let (started, thread) = mpsc::channel();
        let spawned = thread::Builder::new()
            .name("reference-hotkey".into())
            .spawn(move || {
                // SAFETY: plain Win32 calls on this thread's own message queue.
                unsafe {
                    let mut message: MSG = std::mem::zeroed();
                    // Creates the queue before anyone posts to it.
                    PeekMessageW(&mut message, std::ptr::null_mut(), WM_USER, WM_USER, PM_NOREMOVE);
                    let _ = started.send(GetCurrentThreadId());
                    let mut current: Option<Shortcut> = None;
                    while GetMessageW(&mut message, std::ptr::null_mut(), 0, 0) > 0 {
                        if message.message == WM_HOTKEY && message.wParam == HOTKEY_ID as usize {
                            on_press();
                        } else if message.message == WM_APP {
                            while let Ok((wanted, reply)) = received.try_recv() {
                                UnregisterHotKey(std::ptr::null_mut(), HOTKEY_ID);
                                let result = wanted.map_or(Ok(()), register);
                                match result {
                                    Ok(()) => current = wanted,
                                    // Keep the old key working when the new one is taken.
                                    Err(_) => {
                                        if let Some(old) = current {
                                            let _ = register(old);
                                        }
                                    }
                                }
                                let _ = reply.send(result);
                            }
                        }
                    }
                }
            });
        Self {
            thread: spawned.ok().and_then(|_| thread.recv().ok()).unwrap_or(0),
            requests,
        }
    }

    /// Replaces the registered key; `None` turns it off. On failure the previous key stays.
    fn set(&self, shortcut: Option<Shortcut>) -> Result<(), String> {
        use windows_sys::Win32::UI::WindowsAndMessaging::{PostThreadMessageW, WM_APP};
        let failed = || "快捷键监听未能启动，请重启启动器".to_owned();
        if self.thread == 0 {
            return Err(failed());
        }
        let (reply, answer) = mpsc::channel();
        self.requests.send((shortcut, reply)).map_err(|_| failed())?;
        // SAFETY: posting a message without pointers to a thread id we created.
        if unsafe { PostThreadMessageW(self.thread, WM_APP, 0, 0) } == 0 {
            return Err(failed());
        }
        answer.recv_timeout(Duration::from_secs(2)).map_err(|_| failed())?
    }
}

fn register(shortcut: Shortcut) -> Result<(), String> {
    use windows_sys::Win32::{
        Foundation::{ERROR_HOTKEY_ALREADY_REGISTERED, GetLastError},
        UI::Input::KeyboardAndMouse::{MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT, RegisterHotKey},
    };
    let mut modifiers = MOD_NOREPEAT;
    for (held, flag) in [(shortcut.ctrl, MOD_CONTROL), (shortcut.alt, MOD_ALT), (shortcut.shift, MOD_SHIFT)] {
        if held {
            modifiers |= flag;
        }
    }
    // SAFETY: registers a thread hotkey; no pointers are passed.
    if unsafe { RegisterHotKey(std::ptr::null_mut(), HOTKEY_ID, modifiers, shortcut.key.into()) } != 0 {
        return Ok(());
    }
    // SAFETY: reads this thread's last error right after the failed call.
    let code = unsafe { GetLastError() };
    Err(if code == ERROR_HOTKEY_ALREADY_REGISTERED {
        format!("{} 已被其他程序占用，请换一个", shortcut.label())
    } else {
        format!("无法注册 {}（错误 {code}）", shortcut.label())
    })
}

/// Shows the window for `game`, or the last game when `None`, and brings it to the front.
/// Async: creating a window from a synchronous command deadlocks on Windows.
#[tauri::command]
pub(super) async fn reference_open(app: AppHandle, game: Option<i64>) -> Result<(), String> {
    if let Some(game) = game {
        follow(&app, game)?;
    }
    show(&app, true).map_err(|e| e.to_string())?;
    // The launcher is in front now, so an earlier fullscreen warning no longer applies.
    report_fullscreen(&app, false).map_err(|e| e.to_string())
}

/// Makes `game` the one the window shows, without showing it. Called when a game is launched,
/// so the toggle key opens the game being played.
#[tauri::command]
pub(super) async fn reference_follow(app: AppHandle, game: i64) -> Result<(), String> {
    follow(&app, game)
}

/// Remembers a game picked in the window itself, so a restart reopens it.
#[tauri::command]
pub(super) async fn reference_choose(app: AppHandle, game: Option<i64>) -> Result<(), String> {
    let state = app.state::<Reference>();
    state.update(|layout| layout.game = game);
    state.persist()
}

fn follow(app: &AppHandle, game: i64) -> Result<(), String> {
    let state = app.state::<Reference>();
    state.update(|layout| layout.game = Some(game));
    state.persist()?;
    if app.get_webview_window(LABEL).is_some() {
        app.emit_to(LABEL, "reference-game", game).map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[tauri::command]
pub(super) async fn reference_hide(app: AppHandle) -> Result<(), String> {
    match app.get_webview_window(LABEL) {
        Some(window) => hide(&app, &window).map_err(|e| e.to_string()),
        None => Ok(()),
    }
}

#[derive(Serialize)]
pub(super) struct ReferenceState {
    layout: Layout,
    hotkey_error: Option<String>,
    fullscreen: bool,
}

#[tauri::command]
pub(super) fn reference_state(state: State<'_, Reference>) -> ReferenceState {
    ReferenceState {
        layout: state.layout(),
        hotkey_error: lock(&state.hotkey_error).clone(),
        fullscreen: *lock(&state.fullscreen),
    }
}

#[tauri::command]
pub(super) fn reference_sheet(state: State<'_, Desktop>, game: i64) -> Result<Sheet, String> {
    let library = state.library.lock().map_err(|e| e.to_string())?;
    reference::sheet(&library, game).map_err(|e| format!("{e:#}"))
}

#[derive(Serialize)]
pub(super) struct GameChoice {
    id: i64,
    title: String,
}

/// Games the window can switch to: the library, without archived entries.
#[tauri::command]
pub(super) fn reference_games(state: State<'_, Desktop>) -> Result<Vec<GameChoice>, String> {
    let library = state.library.lock().map_err(|e| e.to_string())?;
    let games = library.browse(false, false).map_err(|e| format!("{e:#}"))?;
    Ok(games
        .into_iter()
        .map(|game| GameChoice {
            id: game.id,
            title: game.title,
        })
        .collect())
}

/// Saves the look and the toggle key. A key the launcher or another program already uses is
/// refused and the previous key keeps working. Async so the hotkey thread is never awaited from
/// the main thread.
#[tauri::command]
pub(super) async fn reference_configure(
    app: AppHandle,
    opacity: f64,
    on_top: bool,
    shortcut: Option<Shortcut>,
) -> Result<Layout, String> {
    let state = app.state::<Reference>();
    let next = Layout {
        opacity,
        on_top,
        shortcut,
        ..state.layout()
    };
    next.validate().map_err(|e| format!("{e:#}"))?;
    if let Some(shortcut) = shortcut {
        shortcut.check(&state.data).map_err(|e| format!("{e:#}"))?;
    }
    state.hotkey.set(shortcut)?;
    *lock(&state.hotkey_error) = None;
    state.update(|layout| {
        layout.opacity = opacity;
        layout.on_top = on_top;
        layout.shortcut = shortcut;
    });
    state.persist()?;
    if let Some(window) = app.get_webview_window(LABEL) {
        window.set_always_on_top(on_top).map_err(|e| e.to_string())?;
    }
    Ok(state.layout())
}
