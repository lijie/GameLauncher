use crate::{CheatSync, GuideSync, InstallationChoice, Library, LibrarySync, save_archive, saves};
use anyhow::{Context, Result, ensure};
use serde::Serialize;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

#[derive(Serialize)]
pub struct DriveSync {
    pub library: Option<LibrarySync>,
    pub cheats: Option<CheatSync>,
    pub guides: Option<GuideSync>,
    pub warnings: Vec<String>,
}

pub fn sync_drive(data: &Path) -> Result<DriveSync> {
    let mut library = Library::open(data)?;
    let Some(root) = library.drive_root()? else {
        return Ok(DriveSync {
            library: None,
            cheats: None,
            guides: None,
            warnings: Vec::new(),
        });
    };
    // Retry each game's saves even if a library entry is still downloading.
    let mut warnings = Vec::new();
    let entries = match library.sync_configured_entries() {
        Ok(entries) => entries,
        Err(error) => {
            warnings.push(format!("无法同步游戏库 · {error:#}"));
            None
        }
    };
    // Cheats after entries, so associations can find their game entry.
    let cheats = match shared_folder(&root).and_then(|folder| library.sync_cheats(&folder)) {
        Ok(mut cheats) => {
            warnings.extend(cheats.warnings.drain(..).map(|w| format!("金手指 · {w}")));
            Some(cheats)
        }
        Err(error) => {
            warnings.push(format!("无法同步金手指 · {error:#}"));
            None
        }
    };
    // Guides after entries, so associations can find their canonical game entry.
    let guides = match shared_folder(&root).and_then(|folder| library.sync_guides(&folder)) {
        Ok(guides) => {
            warnings.extend(guides.warnings.iter().map(|w| format!("攻略 · {w}")));
            Some(guides)
        }
        Err(error) => {
            warnings.push(format!("无法同步攻略 · {error:#}"));
            None
        }
    };
    for game in library
        .games()?
        .into_iter()
        .chain(library.games_with_archive_status(true)?)
    {
        let Ok(_lock) = saves::lock_game(data, game.id) else {
            continue;
        };
        if library.ensure_game_idle(game.id).is_err() {
            continue;
        }
        if let Err(error) = migrate_saves(&library, &root, game.id) {
            warnings.push(format!("{} · {error:#}", game.title));
        }
        if let Err(error) = saves::retry_drive(&library, data, game.id, &root) {
            warnings.push(format!("{} · {error:#}", game.title));
        }
    }
    Ok(DriveSync {
        library: entries,
        cheats,
        guides,
        warnings,
    })
}

pub fn associate_game(
    data: &Path,
    source: i64,
    target: i64,
    choice: Option<InstallationChoice>,
) -> Result<()> {
    let mut library = Library::open(data)?;
    let _source_lock = saves::lock_game(data, source)?;
    let _target_lock = saves::lock_game(data, target)?;
    library.associate_entries(source, target, choice)
}

pub(crate) fn shared_folder(root: &Path) -> Result<PathBuf> {
    ensure!(
        root.is_dir(),
        "无法访问「我的云端硬盘」：{}",
        root.display()
    );
    let folder = root.join("GameLauncher");
    create_folder(&folder)?;
    Ok(folder)
}

fn create_folder(folder: &Path) -> Result<()> {
    if folder.is_dir() {
        return Ok(());
    }
    match fs::create_dir(folder) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists && folder.is_dir() => Ok(()),
        Err(error) => Err(error).with_context(|| format!("无法创建目录 {}", folder.display())),
    }
}

pub(crate) fn cloud_folder(library: &Library, root: &Path, game: i64) -> Result<PathBuf> {
    Ok(root
        .join("GameLauncher")
        .join("saves")
        .join(library.shared_entry_id(game)?))
}

pub(crate) fn create_cloud_folder(library: &Library, root: &Path, game: i64) -> Result<PathBuf> {
    let shared = shared_folder(root)?;
    create_folder(&shared.join("saves"))?;
    let folder = cloud_folder(library, root, game)?;
    create_folder(&folder)?;
    Ok(folder)
}

pub(crate) fn migrate_saves(library: &Library, root: &Path, game: i64) -> Result<()> {
    let mut sources = Vec::new();
    if let Some(folder) = library.legacy_save_folder(game)? {
        sources.push(folder);
    }
    for source in library.associated_ids(game)? {
        let folder = cloud_folder(library, root, source)?;
        if folder.try_exists()? {
            sources.push(folder);
        }
        if let Some(folder) = library.legacy_save_folder(source)? {
            sources.push(folder);
        }
    }
    if sources.is_empty() {
        return Ok(());
    }
    let destination = create_cloud_folder(library, root, game)?;
    let mut errors = Vec::new();
    for source in sources {
        if let Err(error) = (|| -> Result<()> {
            let migrated = library.migrated_saves(&source, &destination)?;
            if migrated && !source.is_dir() {
                return Ok(());
            }
            if fs::canonicalize(&source)? == fs::canonicalize(&destination)? {
                return Ok(());
            }
            for version in save_archive::list(&source)? {
                let filename = version.filename();
                let target = destination.join(&filename);
                if !migrated || !target.is_file() {
                    save_archive::copy_version(&source.join(&filename), &target)?;
                }
            }
            library.record_save_migration(&source, &destination)?;
            Ok(())
        })() {
            errors.push(format!("{} · {error:#}", source.display()));
        }
    }
    ensure!(errors.is_empty(), "迁移原有存档失败：{}", errors.join("；"));
    Ok(())
}
