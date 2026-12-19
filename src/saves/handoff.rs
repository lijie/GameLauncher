use super::{
    RestoreSelection, SaveSource, SaveVersion, backups, restore_for_launch,
    validate_local_directory, validate_separate_directories,
};
use crate::{
    GameDetails, Library, drive,
    save_archive::{self, SaveLineage},
};
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum LaunchChoice {
    Automatic,
    ContinueLocal,
    StartNew,
    ShareLocal {
        seen_heads: Option<Vec<String>>,
    },
    ShareVersion {
        version: String,
        seen_heads: Option<Vec<String>>,
    },
    Restore(RestoreSelection),
}

#[derive(Debug, Deserialize, Serialize)]
pub struct SavePrompt {
    pub message: String,
    pub local_save: bool,
    pub can_share: bool,
    pub versions: Vec<SaveVersion>,
    pub heads: Vec<String>,
}

pub(crate) enum PreparedSave {
    Ready {
        restored: bool,
        notice: Option<String>,
    },
    Choice(SavePrompt),
}

#[derive(Serialize)]
pub struct SaveStatus {
    pub directory: Option<PathBuf>,
    pub local_directory: Option<PathBuf>,
    pub drive_configured: bool,
    pub legacy_folder_id: Option<String>,
    pub latest_local: Option<SaveVersion>,
    pub pending: usize,
    pub local_error: Option<String>,
    pub drive_error: Option<String>,
}

pub fn save_status(data: &Path, game: i64) -> Result<SaveStatus> {
    let library = Library::open(data)?;
    let details = library.game_details(game)?;
    let root = library.drive_root()?;
    let state = library.save_state(game)?;
    let versions =
        list_save_versions_with_paths(&version_folders(&library, data, game, SaveSource::Local)?)?;
    let directory = root
        .as_deref()
        .map(|root| drive::cloud_folder(&library, root, game))
        .transpose()?;
    let pending = versions
        .iter()
        .filter(|(version, folder)| !was_written(folder, version, directory.as_deref()))
        .count();
    Ok(SaveStatus {
        directory: directory.or_else(|| {
            details
                .save_sync
                .as_ref()
                .map(|sync| sync.directory.clone())
        }),
        local_directory: details.installation.save_directory,
        drive_configured: root.is_some(),
        legacy_folder_id: if details.save_sync.is_none() {
            library.legacy_folder_id(game)?
        } else {
            None
        },
        latest_local: versions.into_iter().next().map(|(version, _)| version),
        pending,
        local_error: state
            .local_error
            .or_else(|| details.save_sync.and_then(|sync| sync.last_snapshot_error)),
        drive_error: state.drive_error,
    })
}

pub(super) fn version_folders(
    library: &Library,
    data: &Path,
    game: i64,
    source: SaveSource,
) -> Result<Vec<PathBuf>> {
    let game = library.canonical_game(game)?;
    let ids = std::iter::once(game).chain(library.associated_ids(game)?);
    let mut folders = Vec::new();
    match source {
        SaveSource::Backup | SaveSource::Local => {
            for id in ids {
                let folder = match source {
                    SaveSource::Backup => backups(data, id),
                    _ => local_versions(data, id),
                };
                if folder.try_exists()? {
                    folders.push(folder);
                }
            }
        }
        SaveSource::Sync => {
            if let Some(root) = library.drive_root()? {
                // Manual recovery can still read the legacy folder while Drive is unavailable.
                let mut inaccessible = None;
                for id in ids {
                    for folder in [
                        Some(drive::cloud_folder(library, &root, id)?),
                        library.legacy_save_folder(id)?,
                    ]
                    .into_iter()
                    .flatten()
                    {
                        match folder.try_exists() {
                            Ok(true) if !folders.contains(&folder) => folders.push(folder),
                            Ok(_) => {}
                            Err(error) => inaccessible = Some(error),
                        }
                    }
                }
                if folders.is_empty() {
                    if let Some(error) = inaccessible {
                        return Err(error.into());
                    }
                    ensure!(
                        root.is_dir(),
                        "无法访问「我的云端硬盘」：{}",
                        root.display()
                    );
                }
            } else {
                for id in ids {
                    if let Some(folder) = library.legacy_save_folder(id)? {
                        folders.push(folder);
                    }
                }
                ensure!(!folders.is_empty(), "请先设置 Google Drive");
            }
        }
    }
    Ok(folders)
}

fn list_save_versions_with_paths(folders: &[PathBuf]) -> Result<Vec<(SaveVersion, PathBuf)>> {
    let mut versions = Vec::new();
    for folder in folders {
        versions.extend(
            save_archive::list(folder)?
                .into_iter()
                .map(|version| (version, folder.clone())),
        );
    }
    versions.sort_by(|(a, _), (b, _)| a.newest_first(b));
    Ok(versions)
}

fn local_versions(data: &Path, game: i64) -> PathBuf {
    data.join("save-versions").join(game.to_string())
}

fn written_marker(folder: &Path, version: &SaveVersion) -> PathBuf {
    folder.join(format!("{}.written", version.id))
}

fn was_written(folder: &Path, version: &SaveVersion, destination: Option<&Path>) -> bool {
    let stored = fs::read_to_string(written_marker(folder, version)).ok();
    match destination {
        Some(path) => stored.as_deref() == path.to_str() && stored.is_some(),
        None => stored.is_some(),
    }
}

pub(crate) fn retry_drive(library: &Library, data: &Path, game: i64, root: &Path) -> Result<()> {
    let state = library.save_state(game)?;
    let pending = (|| -> Result<()> {
        library.ensure_game_idle(game)?;
        let folders = version_folders(library, data, game, SaveSource::Local)?;
        let destination = drive::cloud_folder(library, root, game)?;
        for (version, folder) in list_save_versions_with_paths(&folders)?.into_iter().rev() {
            if was_written(&folder, &version, Some(&destination)) {
                continue;
            }
            drive::create_cloud_folder(library, root, game)?;
            save_archive::copy_version(
                &folder.join(version.filename()),
                &destination.join(version.filename()),
            )?;
            fs::write(
                written_marker(&folder, &version),
                destination.to_str().context("Drive 路径无效")?,
            )?;
        }
        Ok(())
    })();
    let error = pending.as_ref().err().map(|error| format!("{error:#}"));
    if state.drive_error != error {
        library.record_save_result(game, state.local_error.as_deref(), error.as_deref())?;
    }
    pending
}

/// Capture the current local saves with `parents` as their sources and make the new
/// version the known progress. Used after play and for the pre-use restore point.
pub(super) fn snapshot_local(
    library: &Library,
    data: &Path,
    game: i64,
    local: &Path,
    parents: Vec<String>,
) -> Result<SaveVersion> {
    let folder = local_versions(data, game);
    fs::create_dir_all(&folder)?;
    let (version, fingerprint) =
        save_archive::capture(local, &folder, Some(&SaveLineage { parents }))?;
    library.record_save_base(game, Some(&version.id), fingerprint.as_deref())?;
    Ok(version)
}

pub(super) fn save_snapshot(
    library: &Library,
    data: &Path,
    game: i64,
    details: &GameDetails,
    root: &Path,
    parents: Option<Vec<String>>,
) -> Result<SaveVersion> {
    let result = (|| -> Result<_> {
        let local = validate_local_directory(data, details)?;
        validate_separate_directories(local, root)?;
        let parents = match parents {
            Some(parents) => parents,
            None => library.save_state(game)?.base.into_iter().collect(),
        };
        snapshot_local(library, data, game, local, parents)
    })();
    if let Err(error) = &result {
        let state = library.save_state(game)?;
        library.record_save_result(
            game,
            Some(&format!("{error:#}")),
            state.drive_error.as_deref(),
        )?;
        return result;
    }
    library.record_save_result(game, None, None)?;
    // A failed Drive write leaves the original ZIP in the queue for the next sync.
    let _ = retry_drive(library, data, game, root);
    result
}

struct History {
    versions: BTreeMap<String, (SaveVersion, PathBuf, SaveLineage)>,
}

impl History {
    fn read(library: &Library, root: &Path, game: i64) -> Result<Self> {
        drive::shared_folder(root)?;
        let folder = drive::cloud_folder(library, root, game)?;
        let mut history = Self {
            versions: BTreeMap::new(),
        };
        if folder.try_exists()? {
            for version in save_archive::list(&folder)? {
                history.add(version, &folder)?;
            }
        }
        Ok(history)
    }

    fn add(&mut self, version: SaveVersion, folder: &Path) -> Result<()> {
        if self.versions.contains_key(&version.id) {
            return Ok(());
        }
        let path = folder.join(version.filename());
        let lineage = save_archive::lineage(&path, &version)
            .with_context(|| format!("无法读取存档版本 {}", path.display()))?;
        self.versions
            .insert(version.id.clone(), (version, folder.to_owned(), lineage));
        Ok(())
    }

    fn heads(&self) -> BTreeSet<&str> {
        let mut heads: BTreeSet<_> = self.versions.keys().map(String::as_str).collect();
        for (_, _, lineage) in self.versions.values() {
            for parent in &lineage.parents {
                heads.remove(parent.as_str());
            }
        }
        heads
    }

    fn complete(&self) -> bool {
        let mut remaining = BTreeMap::new();
        let mut children = BTreeMap::<&str, Vec<&str>>::new();
        let mut ready = Vec::new();
        for (id, (_, _, lineage)) in &self.versions {
            if lineage.parents.is_empty() {
                ready.push(id.as_str());
            }
            remaining.insert(id.as_str(), lineage.parents.len());
            for parent in &lineage.parents {
                children.entry(parent).or_default().push(id);
            }
        }
        let mut verified = 0;
        while let Some(id) = ready.pop() {
            verified += 1;
            for child in children.get(id).into_iter().flatten() {
                if let Some(parents) = remaining.get_mut(child) {
                    *parents -= 1;
                    if *parents == 0 {
                        ready.push(child);
                    }
                }
            }
        }
        verified == self.versions.len()
    }

    fn descends_from(&self, version: &str, base: &str) -> bool {
        let mut visited = BTreeSet::new();
        let mut search = vec![version];
        while let Some(id) = search.pop() {
            if id == base {
                return true;
            }
            if visited.insert(id)
                && let Some((_, _, lineage)) = self.versions.get(id)
            {
                search.extend(lineage.parents.iter().map(String::as_str));
            }
        }
        false
    }

    fn sorted_versions(self) -> Vec<SaveVersion> {
        let mut versions: Vec<_> = self
            .versions
            .into_values()
            .map(|(version, _, _)| version)
            .collect();
        versions.sort_unstable_by(SaveVersion::newest_first);
        versions
    }
}

pub(crate) fn prepare_for_launch(
    library: &Library,
    data: &Path,
    game: i64,
    details: &GameDetails,
    choice: LaunchChoice,
) -> Result<PreparedSave> {
    let ready = |restored, notice| Ok(PreparedSave::Ready { restored, notice });
    let root = library.drive_root()?;
    if let LaunchChoice::Restore(selection) = choice {
        if let Some(root) = &root {
            validate_separate_directories(validate_local_directory(data, details)?, root)?;
        }
        restore_for_launch(library, data, game, details, &selection)?;
        return ready(true, None);
    }
    let Some(root) = root else {
        ensure!(
            !matches!(
                choice,
                LaunchChoice::ShareLocal { .. } | LaunchChoice::ShareVersion { .. }
            ),
            "请先设置 Google Drive"
        );
        return ready(false, None);
    };
    let Some(_) = &details.installation.save_directory else {
        return match choice {
            LaunchChoice::StartNew => {
                ready(false, Some("本次未配置存档位置，开始新进度".to_owned()))
            }
            LaunchChoice::Automatic if !library.may_have_shared_saves(game)? => ready(false, None),
            _ => Ok(PreparedSave::Choice(SavePrompt {
                message:
                    "请先在「编辑」中设置本机存档位置以接续 Drive 进度，或确认本次开始新进度。"
                        .to_owned(),
                local_save: false,
                can_share: false,
                versions: Vec::new(),
                heads: Vec::new(),
            })),
        };
    };
    let local = validate_local_directory(data, details)?;
    validate_separate_directories(local, &root)?;
    let fingerprint = save_archive::fingerprint(local);
    let has_save = fingerprint.as_ref().is_err() || fingerprint.as_ref().is_ok_and(Option::is_some);
    match choice {
        LaunchChoice::ContinueLocal => {
            ensure!(has_save, "当前没有可继续的本机存档");
            return ready(false, Some("本次使用本机存档".to_owned()));
        }
        LaunchChoice::StartNew => {
            ensure!(!has_save, "已检测到本机存档，请重新检查后选择");
            library.record_save_base(game, None, None)?;
            return ready(false, Some("本次开始新进度".to_owned()));
        }
        _ => {}
    }

    // Retrying here also covers CLI launches that did not go through the library screen.
    let _ = retry_drive(library, data, game, &root);
    let migration_notice = drive::migrate_saves(library, &root, game)
        .err()
        .map(|error| format!("有旧存档暂未迁移 · {error:#}"));
    let mut history = match History::read(library, &root, game) {
        Ok(history) => history,
        Err(error) if !matches!(choice, LaunchChoice::Automatic) => return Err(error),
        Err(error) if has_save => {
            return ready(
                false,
                Some(format!("无法检查 Drive，本次使用本机存档 · {error:#}")),
            );
        }
        Err(error) => {
            return Ok(PreparedSave::Choice(SavePrompt {
                message: format!("暂时无法检查 Drive 存档 · {error:#}"),
                local_save: false,
                can_share: false,
                versions: Vec::new(),
                heads: Vec::new(),
            }));
        }
    };
    let sharing = match &choice {
        LaunchChoice::ShareLocal { seen_heads } | LaunchChoice::ShareVersion { seen_heads, .. } => {
            Some(seen_heads)
        }
        _ => None,
    };
    if let Some(seen_heads) = sharing {
        if let Some(seen_heads) = seen_heads {
            let seen: BTreeSet<_> = seen_heads.iter().map(String::as_str).collect();
            ensure!(
                history.heads() == seen,
                "Drive 中的存档进度已变化，请重新检查后选择"
            );
        }
        // A local version awaiting publication can still be a competing branch.
        let local_folders = version_folders(library, data, game, SaveSource::Local)?;
        let destination = drive::cloud_folder(library, &root, game)?;
        for (version, folder) in list_save_versions_with_paths(&local_folders)? {
            if !was_written(&folder, &version, Some(&destination)) {
                history.add(version, &folder)?;
            }
        }
    }
    let complete = history.complete();
    let heads = history.heads();
    if sharing.is_some() {
        ensure!(complete, "Drive 上的接续记录尚未完整，请重新检查");
        let restored = if let LaunchChoice::ShareVersion { version, .. } = choice {
            let (_, folder, _) = history
                .versions
                .get(&version)
                .context("所选存档不再可用，请重新检查")?;
            save_archive::restore(folder, &version, local, &backups(data, game))?;
            true
        } else {
            ensure!(has_save, "请先选择要发布的存档");
            false
        };
        save_snapshot(
            library,
            data,
            game,
            details,
            &root,
            Some(heads.into_iter().map(str::to_owned).collect()),
        )?;
        let state = library.save_state(game)?;
        let notice = match state.drive_error {
            Some(error) => format!("已保存到本机，等待写入 Drive · {error}"),
            None => "已将所选接续版本写入 Drive 目录".to_owned(),
        };
        return ready(restored, Some(notice));
    }

    let state = library.save_state(game)?;
    if complete {
        if let Some(&latest) = heads.first().filter(|_| heads.len() == 1) {
            let clean_base = fingerprint
                .as_ref()
                .is_ok_and(|hash| hash == &state.fingerprint)
                && state
                    .base
                    .as_deref()
                    .is_some_and(|base| history.descends_from(latest, base));
            if clean_base && state.base.as_deref() == Some(latest) {
                return ready(false, migration_notice);
            }
            let (version, folder, _) = &history.versions[latest];
            if clean_base || (!has_save && state.base.is_none() && version.has_lineage()) {
                let hash = match save_archive::restore(folder, latest, local, &backups(data, game))
                {
                    Ok(hash) => hash,
                    Err(error) => {
                        return Ok(PreparedSave::Choice(SavePrompt {
                            message: format!("无法自动恢复 Drive 存档 · {error:#}"),
                            local_save: has_save,
                            can_share: false,
                            versions: history.sorted_versions(),
                            heads: Vec::new(),
                        }));
                    }
                };
                library.record_save_base(game, Some(latest), hash.as_deref())?;
                return ready(true, Some("已恢复 Drive 中可接续的存档版本".to_owned()));
            }
        } else if heads.is_empty()
            && state.base.is_none()
            && (has_save || migration_notice.is_none() && !library.may_have_shared_saves(game)?)
        {
            return ready(false, migration_notice);
        }
    }
    let message = if !complete {
        "Drive 上的接续记录尚未完整。请确认同步状态后重新检查。"
    } else if heads.len() > 1 {
        "Drive 中有多条存档进度。请选择本次使用的进度，或发布一份共享接续版本。"
    } else if !has_save && heads.is_empty() {
        "当前未看到此游戏的 Drive 存档。请确认同步状态、重新检查，或开始新进度。"
    } else {
        "无法确认本机存档能否安全接续。请选择本次使用的进度。"
    };
    let heads = heads.into_iter().map(str::to_owned).collect();
    let versions = history.sorted_versions();
    Ok(PreparedSave::Choice(SavePrompt {
        message: migration_notice.map_or_else(
            || message.to_owned(),
            |notice| format!("{message} {notice}"),
        ),
        local_save: has_save,
        can_share: complete && (has_save || !versions.is_empty()),
        versions,
        heads,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn list_save_versions_with_paths_sorts_globally_newest_first() {
        let a = tempfile::tempdir().unwrap();
        let b = tempfile::tempdir().unwrap();
        for (dir, name) in [
            (a.path(), "v2_100_00000000000000000000000000000001_PC.zip"),
            (a.path(), "v2_300_00000000000000000000000000000003_PC.zip"),
            (b.path(), "v2_200_00000000000000000000000000000002_PC.zip"),
            (b.path(), "v2_400_00000000000000000000000000000004_PC.zip"),
        ] {
            fs::write(dir.join(name), b"").unwrap();
        }
        let listed = list_save_versions_with_paths(&[a.path().to_owned(), b.path().to_owned()])
            .unwrap();
        let times: Vec<u64> = listed.iter().map(|(v, _)| v.created_unix_ms).collect();
        assert_eq!(times, vec![400, 300, 200, 100]);
        let upload_order: Vec<u64> = listed
            .into_iter()
            .rev()
            .map(|(v, _)| v.created_unix_ms)
            .collect();
        assert_eq!(upload_order, vec![100, 200, 300, 400]);
    }
}
