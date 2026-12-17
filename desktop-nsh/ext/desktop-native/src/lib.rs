//! desktop-native: the app's Rust (nshm). Exposes the `game-launcher` core to TSX.
//! TypeScript declarations are generated into `.nsh/types/desktop-native.d.ts`.

mod types;

use game_launcher as gl;
use nsh_core::prelude::*;
use nsh_base::theme;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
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
}

#[class]
impl Desktop {
    /// Opens the game library.
    pub fn new() -> Result<Desktop, String> {
        let directory = gl::data_dir().map_err(anyhow_text)?;
        let library = gl::Library::open(&directory).map_err(anyhow_text)?;
        let cli = std::env::current_exe()
            .map_err(|error| error.to_string())?
            .with_file_name("game-launcher.exe");
        Ok(Desktop {
            library: Mutex::new(library),
            directory,
            cli,
        })
    }

    /// Shows the system's file or folder dialog; the path chosen, `None` when cancelled.
    pub async fn choose_path(this: Instance<Self>, kind: PathKind) -> Result<Option<String>, String> {
        let _ = this;
        use nsh_core::file_dialog::{FileFilter, OpenDialog};
        let dialog = match kind {
            PathKind::Executable => OpenDialog::files()
                .title("选择游戏程序")
                .filter(FileFilter::new("游戏程序", ["exe"])),
            PathKind::WorkingDirectory => OpenDialog::folders().title("选择工作目录"),
            PathKind::SaveDirectory => OpenDialog::folders().title("选择存档位置"),
            PathKind::Cover => OpenDialog::files()
                .title("选择游戏封面")
                .filter(FileFilter::new("JPEG 或 PNG 封面", ["jpg", "jpeg", "png"])),
        };
        let picked = pick_paths(dialog).await.map_err(|error| error.to_string())?;
        Ok(picked
            .and_then(|paths| paths.into_iter().next())
            .map(|path| path.display().to_string()))
    }

    /// Games in the library.
    pub fn games(&self, archived: Option<bool>, recent: Option<bool>) -> Result<GameList, String> {
        let library = self.library.lock().map_err(|error| error.to_string())?;
        let entries = library
            .browse(archived.unwrap_or_default(), recent.unwrap_or_default())
            .map_err(|error| error.to_string())?;
        Ok(GameList {
            entries: entries.into_iter().map(Into::into).collect(),
            measure_startup: false,
        })
    }

    /// Games in the library with their overview fields.
    pub fn library_overview(&self, archived: bool) -> Result<GameOverviewList, String> {
        let library = self.library.lock().map_err(|error| error.to_string())?;
        let entries = library.browse_overview(archived).map_err(anyhow_text)?;
        Ok(GameOverviewList {
            entries: entries.into_iter().map(Into::into).collect(),
            measure_startup: false,
        })
    }

    /// Details of one game entry.
    pub fn game_details(&self, id: i64) -> Result<EntryDetails, String> {
        let library = self.library.lock().map_err(|error| error.to_string())?;
        library.entry_details(id).map(Into::into).map_err(anyhow_text)
    }

    /// Play history totals of one game entry.
    pub fn play_stats(&self, id: i64) -> Result<PlayStats, String> {
        let library = self.library.lock().map_err(|error| error.to_string())?;
        library.play_stats(id).map(Into::into).map_err(anyhow_text)
    }

    /// Adds a game entry.
    pub async fn add_game(
        this: Instance<Self>,
        title: String,
        installation: Installation,
        cover: Option<String>,
    ) -> Result<GameSave, String> {
        let directory = this.with(|desktop| desktop.directory.clone());
        let installation = installation.into_core();
        let cover = cover.map(|path| gl::CoverEdit::Set(PathBuf::from(path)));
        let game = run(directory, move |directory| {
            gl::Library::open(directory)?.add_with_cover(title, installation, cover)
        })
        .await?;
        Ok(GameSave::Saved {
            game: game.into(),
            cover_warning: false,
        })
    }

    /// Edits a game entry.
    pub async fn edit_game(
        this: Instance<Self>,
        id: i64,
        edit: GameEdit,
    ) -> Result<GameSave, String> {
        let directory = this.with(|desktop| desktop.directory.clone());
        let edit = edit.into_core();
        let game = run(directory, move |directory| {
            gl::Library::open(directory)?.edit(id, edit)
        })
        .await?;
        Ok(GameSave::Saved {
            game: game.into(),
            cover_warning: false,
        })
    }

    /// Archives or unarchives a game entry.
    pub async fn set_archived(
        this: Instance<Self>,
        id: i64,
        archived: bool,
    ) -> Result<(), String> {
        let directory = this.with(|desktop| desktop.directory.clone());
        run(directory, move |directory| {
            gl::Library::open(directory)?.set_archived(id, archived)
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
        let outcome = run(directory, move |directory| {
            gl::launch_with_tool(&cli, directory, id, &choice, tool.as_ref())
        })
        .await?;
        Ok(outcome.into())
    }

    /// Screenshot capture settings.
    pub async fn screenshot_settings(this: Instance<Self>) -> Result<ScreenshotSettings, String> {
        let directory = this.with(|desktop| desktop.directory.clone());
        let settings = run(directory, gl::screenshots::Settings::load).await?;
        ScreenshotSettings::from_core(&settings)
    }

    /// Saves screenshot capture settings.
    pub async fn save_screenshot_settings(
        this: Instance<Self>,
        settings: ScreenshotSettings,
    ) -> Result<(), String> {
        let directory = this.with(|desktop| desktop.directory.clone());
        let settings = settings.into_core()?;
        run(directory, move |directory| settings.save(directory)).await
    }

    /// Opens a game's screenshot folder.
    pub async fn open_screenshots(this: Instance<Self>, id: i64) -> Result<(), String> {
        let directory = this.with(|desktop| desktop.directory.clone());
        run(directory, move |directory| {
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
        run(directory, move |directory| {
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
        run(directory, move |directory| {
            gl::Library::open(directory)?.configure_drive(root)?;
            gl::sync_drive(directory).map(Into::into)
        })
        .await
    }

    /// Syncs the library and cheats with the cloud drive.
    pub async fn drive_sync(this: Instance<Self>) -> Result<DriveSync, String> {
        let directory = this.with(|desktop| desktop.directory.clone());
        run(directory, |directory| {
            gl::sync_drive(directory).map(Into::into)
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
        run(directory, move |directory| {
            gl::associate_game(directory, source, target, choice)?;
            gl::sync_drive(directory).map(Into::into)
        })
        .await
    }

    /// Save status of one game entry.
    pub async fn save_status(this: Instance<Self>, id: i64) -> Result<SaveStatus, String> {
        let directory = this.with(|desktop| desktop.directory.clone());
        run(directory, move |directory| {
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
        run(directory, move |directory| {
            gl::configure_save_sync(directory, id, Some(folder))?;
            gl::sync_drive(directory).map(Into::into)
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
        run(directory, move |directory| {
            gl::list_save_versions(directory, id, source)
                .map(|versions| versions.into_iter().map(Into::into).collect())
        })
        .await
    }

    /// Takes a save snapshot.
    pub async fn save_snapshot(this: Instance<Self>, id: i64) -> Result<SaveVersion, String> {
        let directory = this.with(|desktop| desktop.directory.clone());
        run(directory, move |directory| {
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
        run(directory, move |directory| {
            gl::restore_and_launch(&cli, directory, id, &selection).map(|_| ())
        })
        .await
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
            std::fs::write(file, metrics.to_string()).map_err(|error| error.to_string())?;
        }
        Ok(())
    }
}

fn anyhow_text(error: anyhow::Error) -> String {
    format!("{error:#}")
}

async fn run<T: Send + 'static>(
    directory: PathBuf,
    operation: impl FnOnce(&Path) -> anyhow::Result<T> + Send + 'static,
) -> Result<T, String> {
    match blocking(move || operation(&directory)).await {
        Ok(Ok(value)) => Ok(value),
        Ok(Err(error)) => Err(anyhow_text(error)),
        Err(error) => Err(error.to_string()),
    }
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
}
