use crate::{GameDetails, Library, SaveSync, save_archive};
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};

mod handoff;

pub use handoff::{LaunchChoice, SavePrompt, SaveStatus, save_status};
pub(crate) use handoff::{PreparedSave, prepare_for_launch, retry_drive};
pub use save_archive::SaveVersion;

#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SaveSource {
    Sync,
    Backup,
    Local,
}

#[derive(Deserialize, Serialize)]
pub struct RestoreSelection {
    pub source: SaveSource,
    pub version: String,
}

pub fn configure_save_sync(directory: &Path, game: i64, folder: Option<PathBuf>) -> Result<()> {
    let library = Library::open(directory)?;
    let _lock = lock_game(directory, game)?;
    library.ensure_game_idle(game)?;
    if let Some(folder) = &folder {
        ensure!(
            folder.is_dir(),
            "请选择已存在的云端存档目录：{}",
            folder.display()
        );
        let details = library.game_details(game)?;
        let local = validate_local_directory(directory, &details)?;
        validate_separate_directories(local, folder)?;
    }
    library.set_save_sync(game, folder)
}

pub fn list_save_versions(
    directory: &Path,
    game: i64,
    source: SaveSource,
) -> Result<Vec<SaveVersion>> {
    let library = Library::open(directory)?;
    let folders = handoff::version_folders(&library, directory, game, source)?;
    let mut versions = std::collections::BTreeMap::new();
    for folder in folders {
        for version in save_archive::list(&folder)? {
            versions.entry(version.id.clone()).or_insert(version);
        }
    }
    let mut versions: Vec<_> = versions.into_values().collect();
    versions.sort_unstable_by(SaveVersion::newest_first);
    Ok(versions)
}

pub fn snapshot_game(directory: &Path, game: i64) -> Result<SaveVersion> {
    let library = Library::open(directory)?;
    let _lock = lock_game(directory, game)?;
    library.ensure_game_idle(game)?;
    save_after_play(&library, directory, game, &library.game_details(game)?)
}

pub(crate) fn save_after_play(
    library: &Library,
    directory: &Path,
    game: i64,
    details: &GameDetails,
) -> Result<SaveVersion> {
    if let Some(root) = library.drive_root()? {
        return handoff::save_snapshot(library, directory, game, details, &root, None);
    }
    let result = (|| {
        let local = validate_local_directory(directory, details)?;
        let folder = &sync_configuration(details)?.directory;
        validate_separate_directories(local, folder)?;
        save_archive::publish(local, folder)
    })();
    library.record_snapshot_error(
        game,
        result.as_ref().err().map(|error| format!("{error:#}")),
    )?;
    result
}

fn restore_for_launch(
    library: &Library,
    directory: &Path,
    game: i64,
    details: &GameDetails,
    selection: &RestoreSelection,
) -> Result<()> {
    let local = validate_local_directory(directory, details)?;
    let version = SaveVersion::parse(&selection.version).context("无效的存档版本 ID")?;
    let mut selected = None;
    for folder in handoff::version_folders(library, directory, game, selection.source)? {
        if folder.join(version.filename()).try_exists()? {
            selected = Some(folder);
            break;
        }
    }
    let versions = selected.context("找不到所选存档版本，请重新检查 Drive")?;
    validate_separate_directories(local, &versions)?;
    let fingerprint = save_archive::restore(
        &versions,
        &selection.version,
        local,
        &backups(directory, game),
    )?;
    let base =
        (!matches!(selection.source, SaveSource::Backup)).then_some(selection.version.as_str());
    library.record_save_base(game, base, fingerprint.as_deref())
}

pub(crate) fn lock_game(directory: &Path, game: i64) -> Result<File> {
    let locks = directory.join("game-locks");
    fs::create_dir_all(&locks)?;
    let lock = File::options()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(locks.join(format!("{game}.lock")))?;
    lock.try_lock().context("游戏正在运行或正在处理存档")?;
    Ok(lock)
}

fn sync_configuration(details: &GameDetails) -> Result<&SaveSync> {
    details.save_sync.as_ref().context("请先设置云端存档目录")
}

fn backups(directory: &Path, game: i64) -> PathBuf {
    directory.join("save-backups").join(game.to_string())
}

fn validate_local_directory<'a>(directory: &Path, details: &'a GameDetails) -> Result<&'a Path> {
    let local = details
        .installation
        .save_directory
        .as_deref()
        .context("请先设置本机存档位置")?;
    let resolved = resolved_path(local)?;
    ensure!(
        resolved.file_name().is_some()
            && !resolved_path(directory)?.starts_with(&resolved)
            && !["save-versions", "save-backups", "game-locks"]
                .iter()
                .any(|name| {
                    resolved_path(&directory.join(name)).is_ok_and(|internal| {
                        resolved.starts_with(&internal) || internal.starts_with(&resolved)
                    })
                })
            && !resolved_path(&details.installation.executable)?.starts_with(&resolved),
        "请选择独立的本机存档文件夹"
    );
    Ok(local)
}

fn validate_separate_directories(local: &Path, sync: &Path) -> Result<()> {
    let lexical = |path: &Path| -> Result<PathBuf> {
        Ok(PathBuf::from(
            std::path::absolute(path)?.to_string_lossy().to_lowercase(),
        ))
    };
    let overlaps = |a: &Path, b: &Path| a.starts_with(b) || b.starts_with(a);
    let resolved_local = resolved_path(local)?;
    ensure!(
        !overlaps(&lexical(local)?, &lexical(sync)?)
            && !resolved_path(sync).is_ok_and(|resolved| overlaps(&resolved_local, &resolved)),
        "本机存档位置和云端存档目录不能重叠"
    );
    Ok(())
}

fn resolved_path(path: &Path) -> Result<PathBuf> {
    let path = std::path::absolute(path)?;
    let mut ancestor = path.as_path();
    let mut missing = Vec::new();
    let resolved = loop {
        match fs::canonicalize(ancestor) {
            Ok(mut existing) => {
                existing.extend(missing.into_iter().rev());
                break existing;
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                let (Some(parent), Some(name)) = (ancestor.parent(), ancestor.file_name()) else {
                    break path;
                };
                missing.push(name);
                ancestor = parent;
            }
            Err(error) => {
                return Err(error).with_context(|| format!("无法读取路径 {}", path.display()));
            }
        }
    };
    Ok(PathBuf::from(resolved.to_string_lossy().to_lowercase()))
}
