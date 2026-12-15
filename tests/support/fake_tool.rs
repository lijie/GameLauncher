//! A harmless stand-in for CE or a trainer, used only by tests.
//! It logs how it was started to `FAKE_TOOL_LOG` and, in `window` mode, shows a
//! minimised window. While `FAKE_TOOL_LOG/dirty` exists it refuses `WM_CLOSE`,
//! like a tool whose unsaved-changes prompt was cancelled.
#![cfg(windows)]
use std::path::PathBuf;
use std::{env, fs, process};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

fn log() -> Option<PathBuf> {
    env::var_os("FAKE_TOOL_LOG").map(PathBuf::from)
}

fn note(event: &str) {
    if let Some(log) = log() {
        let _ = fs::write(log.join(format!("{event}-{}", process::id())), "");
    }
}

unsafe extern "system" fn proc(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match message {
        WM_CLOSE => {
            if log().is_some_and(|log| log.join("dirty").exists()) {
                note("refused");
            } else {
                note("closed");
                unsafe { DestroyWindow(window) };
            }
            0
        }
        WM_DESTROY => {
            unsafe { PostQuitMessage(0) };
            0
        }
        _ => unsafe { DefWindowProcW(window, message, w, l) },
    }
}

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    if let Some(log) = log() {
        let cwd = env::current_dir().unwrap_or_default();
        let text = format!("{}\n{}", cwd.display(), args.join("\n"));
        let _ = fs::write(log.join(format!("started-{}", process::id())), text);
    }
    if env::var("FAKE_TOOL_MODE").as_deref() != Ok("window") {
        return;
    }
    let class: Vec<u16> = "GameLauncherFakeTool\0".encode_utf16().collect();
    // SAFETY: Plain Win32 window setup; all strings outlive the calls.
    unsafe {
        let instance = GetModuleHandleW(std::ptr::null());
        let mut wc: WNDCLASSW = std::mem::zeroed();
        wc.lpfnWndProc = Some(proc);
        wc.hInstance = instance;
        wc.lpszClassName = class.as_ptr();
        RegisterClassW(&wc);
        let window = CreateWindowExW(0, class.as_ptr(), class.as_ptr(), WS_OVERLAPPEDWINDOW,
            CW_USEDEFAULT, CW_USEDEFAULT, 320, 200, std::ptr::null_mut(), std::ptr::null_mut(),
            instance, std::ptr::null());
        ShowWindow(window, SW_SHOWMINNOACTIVE);
        note("window");
        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
            DispatchMessageW(&msg);
        }
    }
}
