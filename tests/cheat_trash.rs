#![cfg(windows)]
//! The cheat trash: a retention period, restore, confirmed permanent deletion, the deletion
//! state across devices, and reclaiming originals nothing references any more.
//! Devices exchange through separate temporary Drive folders; `transport` plays Drive desktop.
use anyhow::Result;
use game_launcher::{Availability, Installation, Library, packages::validate_package};
use std::fs;
use std::path::{Path, PathBuf};
use tempfile::{TempDir, tempdir};

const DAY: i64 = 24 * 60 * 60 * 1000;

struct Device {
    library: Library,
    drive: PathBuf,
}

fn device(root: &Path, name: &str) -> Result<Device> {
    let drive = root.join(name).join("GameLauncher");
    fs::create_dir_all(&drive)?;
    Ok(Device {
        library: Library::open(&root.join(name).join("data"))?,
        drive,
    })
}

impl Device {
    fn sync(&mut self) -> Result<game_launcher::CheatSync> {
        self.library.sync_entries(&self.drive)?;
        self.library.sync_cheats(&self.drive)
    }

    fn listed(&self, resource: &str) -> bool {
        self.library.cheat_resources().unwrap().iter().any(|r| r.id == resource)
    }

    fn trashed(&self, resource: &str) -> bool {
        self.library.cheat_trash().unwrap().iter().any(|r| r.id == resource)
    }
}

fn files(from: &Path) -> Vec<PathBuf> {
    let mut found = vec![];
    let mut stack = vec![from.to_owned()];
    while let Some(dir) = stack.pop() {
        for entry in fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                stack.push(path);
            } else {
                found.push(path.strip_prefix(from).unwrap().to_owned());
            }
        }
    }
    found.sort();
    found
}

/// Mirror `from`'s Drive folder into `to`'s, deletions included, as Drive desktop would.
fn mirror(from: &Device, to: &Device) -> Result<()> {
    for file in files(&to.drive) {
        if !from.drive.join(&file).exists() {
            fs::remove_file(to.drive.join(&file))?;
        }
    }
    for file in files(&from.drive) {
        let target = to.drive.join(&file);
        fs::create_dir_all(target.parent().unwrap())?;
        fs::copy(from.drive.join(&file), target)?;
    }
    Ok(())
}

/// One shared Drive: sync each device in turn, passing the folder along, until quiet.
fn settle(devices: &mut [&mut Device]) -> Result<()> {
    for _ in 0..5 {
        let mut changed = 0;
        for i in 0..devices.len() {
            let report = devices[i].sync()?;
            changed += report.published + report.received;
            for j in 0..devices.len() {
                if i != j {
                    mirror(devices[i], devices[j])?;
                }
            }
        }
        if changed == 0 {
            return Ok(());
        }
    }
    anyhow::bail!("the devices did not converge")
}

fn add_game(library: &mut Library, title: &str) -> Result<i64> {
    Ok(library
        .add(
            title.into(),
            Installation {
                executable: std::env::current_exe()?,
                args: vec![],
                working_directory: None,
                save_directory: None,
            },
            None,
        )?
        .id)
}

fn table(dir: &TempDir, name: &str, bytes: &[u8]) -> Result<PathBuf> {
    let path = dir.path().join("in").join(name);
    fs::create_dir_all(path.parent().unwrap())?;
    fs::write(&path, bytes)?;
    Ok(path)
}

struct Collection {
    game: i64,
    /// A table with two versions.
    table: String,
    /// A trainer folder; its `data/设置.ini` is shared with `other`.
    trainer: String,
    trainer_version: String,
    /// Another trainer with the same settings file.
    other: String,
    /// Original of the trainer's `Trainer.exe`, listed by nothing else.
    trainer_exe: String,
    /// Original of the shared `data/设置.ini`.
    settings: String,
}

fn collect(dir: &TempDir, library: &mut Library) -> Result<Collection> {
    let game = add_game(library, "示例游戏")?;
    let mut first = validate_package(&table(dir, "示例.CT", b"<CheatTable v1/>")?, None)?;
    first.retarget(Some(game), None);
    let table_id = library.import_package(&first)?;
    let mut second = validate_package(&table(dir, "示例 v2.CT", b"<CheatTable v2/>")?, None)?;
    second.retarget(Some(game), Some(table_id.clone()));
    library.import_package(&second)?;

    let mut packages = Vec::new();
    let mut originals = Vec::new();
    for (name, exe) in [("训练器", &b"MZ trainer"[..]), ("另一个训练器", &b"MZ other"[..])] {
        let folder = dir.path().join("in").join(name);
        fs::create_dir_all(folder.join("data"))?;
        fs::write(folder.join("Trainer.exe"), exe)?;
        fs::write(folder.join("data").join("设置.ini"), "[热键]\nF1=无敌")?;
        let mut package = validate_package(&folder, None)?;
        package.retarget(Some(game), None);
        let object = |suffix: &str| {
            let files = &package.version().files;
            files.iter().find(|f| f.path.ends_with(suffix)).unwrap().object_id.clone()
        };
        originals.push((object("Trainer.exe"), object(".ini")));
        packages.push(library.import_package(&package)?);
    }
    let trainer_version = library.cheat_versions(&packages[0])?[0].id.clone();
    Ok(Collection {
        game,
        table: table_id,
        trainer: packages[0].clone(),
        trainer_version,
        other: packages[1].clone(),
        trainer_exe: originals[0].0.clone(),
        settings: originals[0].1.clone(),
    })
}

#[test]
fn a_deleted_resource_waits_in_the_trash_for_thirty_days_and_can_be_restored() -> Result<()> {
    let dir = tempdir()?;
    let mut a = device(dir.path(), "a")?;
    let c = collect(&dir, &mut a.library)?;
    assert_eq!(a.library.cheat_trash_days()?, 30);

    a.library.delete_cheat(&c.trainer)?;
    assert!(!a.listed(&c.trainer));
    let trash = a.library.cheat_trash()?;
    assert_eq!(trash.len(), 1);
    let deleted = trash[0].deleted_unix_ms;
    assert_eq!(trash[0].expires_unix_ms, deleted + 30 * DAY);
    assert_eq!(trash[0].metadata.name, "训练器");

    // A day before the period ends nothing is removed.
    assert!(a.library.purge_expired_cheats(deleted + 29 * DAY)?.is_empty());
    assert!(a.trashed(&c.trainer));
    a.library.restore_cheat(&c.trainer)?;
    assert!(a.listed(&c.trainer) && !a.trashed(&c.trainer));
    assert_eq!(a.library.cheat_versions(&c.trainer)?[0].id, c.trainer_version);

    // Deleted again, it is removed for good once the period has passed.
    a.library.delete_cheat(&c.trainer)?;
    let deleted = a.library.cheat_trash()?[0].deleted_unix_ms;
    assert_eq!(a.library.purge_expired_cheats(deleted + 30 * DAY)?, [c.trainer.clone()]);
    assert!(!a.listed(&c.trainer) && !a.trashed(&c.trainer));
    assert!(a.library.restore_cheat(&c.trainer).is_err());
    Ok(())
}

#[test]
fn permanent_deletion_keeps_originals_that_another_resource_still_lists() -> Result<()> {
    let dir = tempdir()?;
    let mut a = device(dir.path(), "a")?;
    let c = collect(&dir, &mut a.library)?;
    let other = a.library.cheat_versions(&c.other)?.remove(0);

    assert!(a.library.purge_cheat(&c.trainer).is_err(), "only what is in the trash");
    a.library.delete_cheat(&c.trainer)?;
    a.library.purge_cheat(&c.trainer)?;
    assert!(!a.trashed(&c.trainer) && !a.listed(&c.trainer));
    assert!(a.library.cheat_versions(&c.trainer)?.is_empty());

    // The settings file both trainers list is still readable through the other one.
    assert_eq!(a.library.cheat_availability(&other.id)?, Availability::Complete);
    let out = dir.path().join("out");
    a.library.export_package(&c.other, Some(&other.id), &out)?;
    let settings = files(&out).into_iter().find(|f| f.ends_with("设置.ini")).expect("exported");
    assert_eq!(fs::read_to_string(out.join(settings))?, "[热键]\nF1=无敌");
    Ok(())
}

#[test]
fn archiving_the_game_leaves_its_resources_out_of_the_trash() -> Result<()> {
    let dir = tempdir()?;
    let mut a = device(dir.path(), "a")?;
    let c = collect(&dir, &mut a.library)?;
    a.library.set_archived(c.game, true)?;
    assert!(a.library.purge_expired_cheats(i64::MAX / 2)?.is_empty());
    for resource in [&c.table, &c.trainer, &c.other] {
        assert!(a.listed(resource) && !a.trashed(resource));
    }
    assert_eq!(a.library.cheat_versions(&c.table)?.len(), 2);
    Ok(())
}

/// Drive files whose relative path contains `part`.
fn on_drive(device: &Device, part: &str) -> usize {
    files(&device.drive)
        .iter()
        .filter(|f| f.to_string_lossy().replace('\\', "/").contains(part))
        .count()
}

#[test]
fn the_trash_travels_restoring_brings_back_associations_and_purging_is_final_everywhere() -> Result<()> {
    use game_launcher::catalog::Scope;
    let dir = tempdir()?;
    let (mut a, mut b) = (device(dir.path(), "a")?, device(dir.path(), "b")?);
    let c = collect(&dir, &mut a.library)?;
    a.library.set_cheat_default(c.game, Scope::Shared, Some(&c.trainer_version))?;
    settle(&mut [&mut a, &mut b])?;
    let game_b = b.library.browse(false, false)?[0].id;
    let entry = a.library.shared_entry_id(c.game)?;

    // Deleted on A: it waits in B's trash too, with the same deletion time.
    a.library.delete_cheat(&c.trainer)?;
    settle(&mut [&mut a, &mut b])?;
    assert!(!b.listed(&c.trainer));
    assert_eq!(
        b.library.cheat_trash()?[0].deleted_unix_ms,
        a.library.cheat_trash()?[0].deleted_unix_ms
    );
    assert_eq!(b.library.cheat_defaults(game_b)?.effective(), None);

    // Restored on B: A gets it back still linked to the game and as the shared default.
    b.library.restore_cheat(&c.trainer)?;
    settle(&mut [&mut a, &mut b])?;
    for (device, game) in [(&a, c.game), (&b, game_b)] {
        assert!(device.listed(&c.trainer) && !device.trashed(&c.trainer));
        let resource = device.library.cheat_resources()?.into_iter().find(|r| r.id == c.trainer).unwrap();
        assert_eq!(resource.entry_id.as_deref(), Some(entry.as_str()));
        assert_eq!(device.library.cheat_defaults(game)?.effective(), Some(c.trainer_version.as_str()));
    }

    // C is a device that went offline before the deletion, with the trainer still listed.
    let mut old = device(dir.path(), "c")?;
    mirror(&a, &old)?;
    old.sync()?;
    assert!(old.listed(&c.trainer));

    a.library.delete_cheat(&c.trainer)?;
    a.library.purge_cheat(&c.trainer)?;
    settle(&mut [&mut a, &mut b])?;
    assert!(!b.listed(&c.trainer) && !b.trashed(&c.trainer));
    assert!(b.library.cheat_versions(&c.trainer)?.is_empty());
    assert_eq!(on_drive(&a, &format!("{}/versions/", c.trainer)), 0);
    assert_eq!(on_drive(&a, &format!("Objects/{}", c.trainer_exe)), 0, "only it listed the exe");
    assert_eq!(on_drive(&a, &format!("Objects/{}", c.settings)), 1, "the other trainer lists it");

    // C reconnects: its old files do not bring the trainer back, nor its originals onto Drive.
    let mut shared_with_c = old;
    for file in files(&a.drive) {
        let target = shared_with_c.drive.join(&file);
        fs::create_dir_all(target.parent().unwrap())?;
        fs::copy(a.drive.join(&file), target)?;
    }
    settle(&mut [&mut shared_with_c, &mut a, &mut b])?;
    for device in [&a, &b, &shared_with_c] {
        assert!(!device.listed(&c.trainer) && !device.trashed(&c.trainer));
        assert!(device.library.cheat_conflicts()?.is_empty());
    }
    assert_eq!(on_drive(&a, &format!("{}/versions/", c.trainer)), 0);
    assert_eq!(on_drive(&a, &format!("Objects/{}", c.trainer_exe)), 0);
    assert_eq!(b.library.cheat_availability(&b.library.cheat_versions(&c.other)?[0].id)?, Availability::Complete);
    Ok(())
}

#[test]
fn the_retention_period_is_shared_and_expiry_on_one_device_reaches_the_others() -> Result<()> {
    let dir = tempdir()?;
    let (mut a, mut b) = (device(dir.path(), "a")?, device(dir.path(), "b")?);
    let c = collect(&dir, &mut a.library)?;
    assert!(a.library.set_cheat_trash_days(0).is_err());
    a.library.set_cheat_trash_days(7)?;
    a.library.delete_cheat(&c.table)?;
    settle(&mut [&mut a, &mut b])?;
    assert_eq!(b.library.cheat_trash_days()?, 7);
    let trashed = &b.library.cheat_trash()?[0];
    assert_eq!(trashed.expires_unix_ms - trashed.deleted_unix_ms, 7 * DAY);

    // B passes the seven days first (simulated); A learns of it at the next exchange.
    assert!(b.library.purge_expired_cheats(trashed.deleted_unix_ms + 6 * DAY)?.is_empty());
    assert_eq!(b.library.purge_expired_cheats(trashed.expires_unix_ms)?, [c.table.clone()]);
    settle(&mut [&mut a, &mut b])?;
    assert!(!a.trashed(&c.table) && !a.listed(&c.table));
    assert!(a.library.cheat_versions(&c.table)?.is_empty());
    Ok(())
}

#[test]
fn restoring_offline_while_another_device_purges_brings_the_content_back_everywhere() -> Result<()> {
    let dir = tempdir()?;
    let (mut a, mut b) = (device(dir.path(), "a")?, device(dir.path(), "b")?);
    let c = collect(&dir, &mut a.library)?;
    a.library.delete_cheat(&c.trainer)?;
    settle(&mut [&mut a, &mut b])?;

    // A purges and cleans Drive while B, offline, restores.
    a.library.purge_cheat(&c.trainer)?;
    a.sync()?;
    assert_eq!(on_drive(&a, &format!("Objects/{}", c.trainer_exe)), 0);
    b.library.restore_cheat(&c.trainer)?;

    mirror(&a, &b)?;
    settle(&mut [&mut b, &mut a])?;
    for device in [&a, &b] {
        assert!(device.listed(&c.trainer) && !device.trashed(&c.trainer));
        assert!(device.library.cheat_conflicts()?.is_empty());
        let versions = device.library.cheat_versions(&c.trainer)?;
        assert_eq!(versions[0].id, c.trainer_version);
        assert_eq!(device.library.cheat_availability(&versions[0].id)?, Availability::Complete);
    }
    Ok(())
}

#[test]
fn a_version_a_pending_choice_names_stays_readable_until_the_choice_is_made() -> Result<()> {
    use game_launcher::catalog::Scope;
    let dir = tempdir()?;
    let (mut a, mut b) = (device(dir.path(), "a")?, device(dir.path(), "b")?);
    let c = collect(&dir, &mut a.library)?;
    settle(&mut [&mut a, &mut b])?;
    let game_b = b.library.browse(false, false)?[0].id;
    let table_version = a.library.cheat_versions(&c.table)?[0].id.clone();
    // Offline, the two devices pick different shared defaults.
    a.library.set_cheat_default(c.game, Scope::Shared, Some(&c.trainer_version))?;
    b.library.set_cheat_default(game_b, Scope::Shared, Some(&table_version))?;
    settle(&mut [&mut a, &mut b])?;
    let pending = a.library.cheat_conflicts()?;
    assert_eq!(pending.len(), 1);

    a.library.delete_cheat(&c.trainer)?;
    a.library.purge_cheat(&c.trainer)?;
    settle(&mut [&mut a, &mut b])?;
    for device in [&a, &b] {
        assert!(!device.listed(&c.trainer) && !device.trashed(&c.trainer));
        assert_eq!(device.library.cheat_availability(&c.trainer_version)?, Availability::Complete);
    }

    let table_choice = pending[0].candidates.iter().position(|v| v == table_version.as_str()).unwrap();
    a.library.resolve_cheat_conflict(&pending[0].record, &pending[0].path, table_choice)?;
    settle(&mut [&mut a, &mut b])?;
    for device in [&a, &b] {
        assert!(device.library.cheat_conflicts()?.is_empty());
        assert!(device.library.cheat_availability(&c.trainer_version).is_err(), "reclaimed");
    }
    assert_eq!(on_drive(&a, &format!("Objects/{}", c.trainer_exe)), 0);
    Ok(())
}

#[test]
fn a_resource_with_its_own_pending_choice_waits_in_the_trash() -> Result<()> {
    let dir = tempdir()?;
    let (mut a, mut b) = (device(dir.path(), "a")?, device(dir.path(), "b")?);
    let c = collect(&dir, &mut a.library)?;
    settle(&mut [&mut a, &mut b])?;
    a.library.update_cheat_source(&c.trainer, "https://example.com/a")?;
    b.library.update_cheat_source(&c.trainer, "https://example.com/b")?;
    settle(&mut [&mut a, &mut b])?;
    assert_eq!(a.library.cheat_conflicts()?.len(), 1);

    a.library.delete_cheat(&c.trainer)?;
    let deleted = a.library.cheat_trash()?[0].deleted_unix_ms;
    assert!(a.library.purge_cheat(&c.trainer).is_err());
    assert!(a.library.purge_expired_cheats(deleted + 365 * DAY)?.is_empty());
    assert!(a.trashed(&c.trainer));
    assert_eq!(a.library.cheat_availability(&c.trainer_version)?, Availability::Complete);
    Ok(())
}

#[test]
fn a_resource_deleted_before_the_trash_existed_starts_its_period_on_upgrade() -> Result<()> {
    let dir = tempdir()?;
    let path = dir.path().join("db");
    let mut library = Library::open(&path)?;
    let metadata = game_launcher::catalog::Metadata { name: "旧删除".into(), ..Default::default() };
    let resource = library.create_cheat(&metadata, None)?;
    drop(library);
    // The state ticket 17 left behind: version 17, a deletion marker without a time.
    let connection = rusqlite::Connection::open(path.join("library.sqlite3"))?;
    connection.execute_batch(
        "DROP TABLE cheat_trash_settings; DROP TABLE cheat_sync_freed;
         ALTER TABLE cheat_resources DROP COLUMN deleted_unix_ms;
         ALTER TABLE cheat_resources DROP COLUMN purged;
         UPDATE cheat_resources SET deleted = 1;
         PRAGMA user_version = 17;",
    )?;
    drop(connection);

    let before = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?.as_millis() as i64;
    let mut library = Library::open(&path)?;
    let trash = library.cheat_trash()?;
    assert_eq!(trash.len(), 1);
    assert!((trash[0].deleted_unix_ms - before).abs() < DAY);
    library.restore_cheat(&resource)?;
    assert_eq!(library.cheat_resources()?.len(), 1);
    Ok(())
}

#[test]
fn a_device_returning_after_the_period_takes_a_restore_before_expiring_anything() -> Result<()> {
    let dir = tempdir()?;
    let (mut a, mut b) = (device(dir.path(), "a")?, device(dir.path(), "b")?);
    let c = collect(&dir, &mut a.library)?;
    a.library.delete_cheat(&c.table)?;
    settle(&mut [&mut a, &mut b])?;
    // B restores on day 5 while A is away; A edits the table's notes offline.
    b.library.restore_cheat(&c.table)?;
    b.sync()?;
    mirror(&b, &a)?;
    let version = a.library.cheat_versions(&c.table)?[0].id.clone();
    a.library.edit_cheat_notes(&version, "先读档", &[])?;

    // A comes back after the whole period.
    let later = a.library.cheat_trash()?[0].expires_unix_ms + DAY;
    a.library.sync_entries(&a.drive)?;
    a.library.sync_cheats_at(&a.drive, later)?;
    assert!(a.listed(&c.table) && !a.trashed(&c.table));
    assert_eq!(a.library.cheat_versions(&c.table)?[0].data.instructions, "先读档");
    settle(&mut [&mut a, &mut b])?;
    assert_eq!(b.library.cheat_versions(&c.table)?[0].data.instructions, "先读档");
    Ok(())
}
