//! Local preferences and one screenshot listener per tracked play session.
mod capture;
#[cfg(test)]
mod tests;

use crate::{Library, reference::Shortcut};
use anyhow::{Context, Result, ensure};
use image::{
    ImageEncoder, RgbImage,
    codecs::png::{CompressionType, FilterType, PngEncoder},
};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
    sync::mpsc,
    thread,
    time::Duration,
};
use windows::{
    Win32::{
        Media::Audio::{PlaySoundW, SND_MEMORY, SND_NODEFAULT, SND_SYNC},
        System::{Com::CoTaskMemFree, SystemInformation::GetLocalTime},
        UI::{
            Input::KeyboardAndMouse::GetAsyncKeyState,
            Shell::{FOLDERID_Pictures, KF_FLAG_DONT_VERIFY, SHGetKnownFolderPath},
        },
    },
    core::PCWSTR,
};

#[derive(Serialize, Deserialize, Debug, PartialEq)]
pub struct Settings {
    enabled: bool,
    key: u8,
    ctrl: bool,
    alt: bool,
    shift: bool,
    root: PathBuf,
    sound: bool,
}

const FILE: &str = "screenshots.json";

impl Settings {
    pub fn load(data: &Path) -> Result<Self> {
        match fs::read(data.join(FILE)) {
            Ok(bytes) => {
                let settings: Self = serde_json::from_slice(&bytes)?;
                settings.validate()?;
                Ok(settings)
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                let pictures =
                    unsafe { SHGetKnownFolderPath(&FOLDERID_Pictures, KF_FLAG_DONT_VERIFY, None)? };
                let path = unsafe { pictures.to_string() };
                unsafe { CoTaskMemFree(Some(pictures.0.cast())) };
                Ok(Self {
                    enabled: true,
                    key: 123,
                    ctrl: false,
                    alt: false,
                    shift: false,
                    root: PathBuf::from(path?)
                        .join("GameLauncher")
                        .join("Screenshots"),
                    sound: true,
                })
            }
            Err(e) => Err(e.into()),
        }
    }

    fn validate(&self) -> Result<()> {
        ensure!(self.root.is_absolute(), "请选择绝对路径");
        self.shortcut().validate()
    }

    fn shortcut(&self) -> Shortcut {
        Shortcut {
            key: self.key,
            ctrl: self.ctrl,
            alt: self.alt,
            shift: self.shift,
        }
    }

    /// The capture key, while screenshots are on.
    pub(crate) fn hotkey(&self) -> Option<Shortcut> {
        self.enabled.then(|| self.shortcut())
    }

    pub fn save(&self, data: &Path) -> Result<()> {
        self.validate()?;
        if let (Some(key), Some(toggle)) = (self.hotkey(), crate::reference::Layout::load(data).shortcut) {
            ensure!(
                key != toggle,
                "{} 已是金手指速查窗口的切换键，请换一个",
                toggle.label()
            );
        }
        let mut temp = tempfile::NamedTempFile::new_in(data)?;
        serde_json::to_writer(&mut temp, self)?;
        temp.persist(data.join(FILE))?;
        Ok(())
    }
}

pub fn folder(data: &Path, id: i64) -> Result<PathBuf> {
    game_folder(data, id, &Settings::load(data)?.root)
}

fn game_folder(data: &Path, id: i64, root: &Path) -> Result<PathBuf> {
    let name = Library::open(data)?.screenshot_directory_name(id)?;
    let path = root.join(name);
    fs::create_dir_all(&path).with_context(|| format!("无法创建截图目录 {}", path.display()))?;
    Ok(path)
}

fn timestamp() -> String {
    let t = unsafe { GetLocalTime() };
    format!(
        "{:04}-{:02}-{:02}_{:02}-{:02}-{:02}-{:03}",
        t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond, t.wMilliseconds
    )
}

fn save_png(folder: &Path, stamp: &str, image: &RgbImage) -> Result<()> {
    let mut temp = tempfile::NamedTempFile::new_in(folder)?;
    PngEncoder::new_with_quality(&mut temp, CompressionType::Fast, FilterType::Sub).write_image(
        image.as_raw(),
        image.width(),
        image.height(),
        image::ExtendedColorType::Rgb8,
    )?;
    let mut name = format!("{stamp}.png");
    for n in 1.. {
        match temp.persist_noclobber(folder.join(name)) {
            Ok(_) => return Ok(()),
            Err(e) if e.error.kind() == io::ErrorKind::AlreadyExists => {
                temp = e.file;
                name = format!("{stamp}-{n}.png");
            }
            Err(e) => return Err(e.into()),
        }
    }
    unreachable!()
}

fn log(data: &Path, error: &anyhow::Error) {
    if let Ok(mut f) = fs::OpenOptions::new()
        .append(true)
        .create(true)
        .open(data.join("screenshots.log"))
    {
        let _ = writeln!(f, "{} {error:#}", timestamp());
    }
}

fn feedback(success: bool) {
    // Mono 8 kHz PCM. Two short mechanical clicks, or a descending error tone.
    let mut wav = b"RIFF\x24\x05\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0\x40\x1f\0\0\x40\x1f\0\0\x01\0\x08\0data\0\x05\0\0".to_vec();
    let mut noise = 1u32;
    for i in 0..1280 {
        let t = i as f32;
        noise = noise.wrapping_mul(1664525).wrapping_add(1013904223);
        let sample = if success {
            ((noise >> 24) as f32 - 128.) * 0.65 * (-(t % 640.) / 85.).exp()
        } else {
            (t * (0.42 - t * 0.00012)).sin() * 50. * (1. - t / 1280.)
        };
        wav.push((128. + sample) as u8);
    }
    // SND_MEMORY interprets the pointer as RIFF bytes. Synchronous playback keeps it alive.
    unsafe {
        let _ = PlaySoundW(
            PCWSTR(wav.as_ptr().cast()),
            None,
            SND_MEMORY | SND_SYNC | SND_NODEFAULT,
        );
    }
}

pub(crate) struct Listener {
    stop: mpsc::Sender<()>,
    worker: Option<thread::JoinHandle<()>>,
}

impl Drop for Listener {
    fn drop(&mut self) {
        self.stop();
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

impl Listener {
    pub(crate) fn stop(&self) {
        let _ = self.stop.send(());
    }
}

fn down(key: u8) -> bool {
    unsafe { GetAsyncKeyState(key.into()) < 0 }
}

fn pressed(
    settings: &Settings,
    held: &mut bool,
    key: bool,
    modifiers: impl Fn(u8) -> bool,
) -> bool {
    !std::mem::replace(held, key)
        && key
        && modifiers(17) == settings.ctrl
        && modifiers(18) == settings.alt
        && modifiers(16) == settings.shift
}

pub(crate) fn listen(data: &Path, id: i64, pid: u32) -> Option<Listener> {
    let start = || -> Result<Option<Listener>> {
        let settings = Settings::load(data)?;
        if !settings.enabled {
            return Ok(None);
        }
        let dir = data.to_owned();
        let (stop, done) = mpsc::channel();
        let worker = thread::Builder::new()
            .name("screenshot-keys".into())
            .spawn(move || {
                if let Err(error) = run(&dir, id, pid, settings, done) {
                    log(&dir, &error);
                }
            })?;
        Ok(Some(Listener {
            stop,
            worker: Some(worker),
        }))
    };
    start().unwrap_or_else(|error| {
        log(data, &error);
        None
    })
}

fn run(data: &Path, id: i64, pid: u32, settings: Settings, done: mpsc::Receiver<()>) -> Result<()> {
    thread::scope(|scope| -> Result<()> {
        let settings = &settings;
        let (request, requests) = mpsc::sync_channel::<(usize, String)>(8);
        let (encode, images) = mpsc::sync_channel::<(String, Result<RgbImage>)>(2);
        thread::Builder::new()
            .name("screenshot-png".into())
            .spawn_scoped(scope, move || {
                let mut destination: Option<PathBuf> = None;
                for (stamp, image) in images {
                    let result = image.and_then(|pixels| {
                        let folder = match &destination {
                            Some(path) if path.is_dir() => path,
                            _ => destination.insert(game_folder(data, id, &settings.root)?),
                        };
                        save_png(folder, &stamp, &pixels)
                    });
                    if let Err(error) = &result {
                        log(data, error);
                    }
                    if settings.sound {
                        feedback(result.is_ok());
                    }
                }
            })?;
        thread::Builder::new()
            .name("screenshot-capture".into())
            .spawn_scoped(scope, move || {
                for (hwnd, stamp) in requests {
                    let image = capture::capture(pid, hwnd);
                    if encode.send((stamp, image)).is_err() {
                        break;
                    }
                }
            })?;
        let mut held = down(settings.key);
        while let Err(mpsc::RecvTimeoutError::Timeout) =
            done.recv_timeout(Duration::from_millis(10))
        {
            if pressed(settings, &mut held, down(settings.key), down)
                && let Some(hwnd) = capture::foreground(pid)
                && request.try_send((hwnd, timestamp())).is_err()
            {
                log(data, &anyhow::anyhow!("截图队列已满"));
                if settings.sound {
                    feedback(false);
                }
            }
        }
        Ok(())
    })
}
