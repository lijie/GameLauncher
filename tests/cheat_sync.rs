#![cfg(windows)]
//! Two devices exchange cheats through two separate Drive folders. `transport` plays
//! Drive desktop: it copies whichever files the test chooses, in the order chosen.
use anyhow::Result;
use game_launcher::{Installation, Library, packages::validate_package};
use std::fs;
use std::path::{Path, PathBuf};
use tempfile::{TempDir, tempdir};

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
}

/// Every file below `from`, relative and sorted.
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

/// Copy the files of `from` whose relative path satisfies `pick`.
fn transport(from: &Device, to: &Device, pick: impl Fn(&str) -> bool) -> Result<usize> {
    let mut copied = 0;
    for file in files(&from.drive) {
        let name = file.to_string_lossy().replace('\\', "/");
        if pick(&name) {
            let target = to.drive.join(&file);
            fs::create_dir_all(target.parent().unwrap())?;
            fs::copy(from.drive.join(&file), target)?;
            copied += 1;
        }
    }
    Ok(copied)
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

fn export_all(library: &Library, out: &Path) -> Result<()> {
    fs::create_dir_all(out)?;
    for resource in library.cheat_resources()? {
        for version in library.cheat_versions(&resource.id)? {
            library.export_package(
                &resource.id,
                Some(&version.id),
                &out.join(format!("{}-{}", resource.id, version.id)),
            )?;
        }
    }
    Ok(())
}

/// Compare two exported trees byte for byte.
fn assert_same_tree(a: &Path, b: &Path) {
    assert_eq!(files(a), files(b));
    for file in files(a) {
        assert_eq!(
            fs::read(a.join(&file)).unwrap(),
            fs::read(b.join(&file)).unwrap(),
            "{}",
            file.display()
        );
    }
}

fn table(dir: &TempDir, name: &str, bytes: &[u8]) -> Result<PathBuf> {
    let path = dir.path().join("in").join(name);
    fs::create_dir_all(path.parent().unwrap())?;
    fs::write(&path, bytes)?;
    Ok(path)
}

#[test]
fn a_table_arrives_on_the_other_device_with_the_same_ids_and_bytes() -> Result<()> {
    let dir = tempdir()?;
    let (mut a, mut b) = (device(dir.path(), "a")?, device(dir.path(), "b")?);
    let game = add_game(&mut a.library, "示例游戏")?;
    let mut package = validate_package(&table(&dir, "原名.CT", b"<CheatTable/>")?, None)?;
    package.retarget(Some(game), None);
    let resource = a.library.import_package(&package)?;
    a.sync()?;

    transport(&a, &b, |_| true)?;
    b.sync()?;

    let received = b.library.cheat_resources()?;
    assert_eq!(received.len(), 1);
    assert_eq!(received[0].id, resource);
    assert_eq!(
        received[0].entry_id.as_deref(),
        Some(a.library.shared_entry_id(game)?.as_str())
    );
    export_all(&a.library, &dir.path().join("out-a"))?;
    export_all(&b.library, &dir.path().join("out-b"))?;
    assert_same_tree(&dir.path().join("out-a"), &dir.path().join("out-b"));
    Ok(())
}

struct Collection {
    game: i64,
    table: String,
    trainer: String,
    trainer_version: String,
    trainer_exe: String,
    text: String,
    text_edit: String,
}

/// Two CT releases, a trainer folder with its files, and a Chinese text resource with an edit.
fn collect(dir: &TempDir, a: &mut Device) -> Result<Collection> {
    let game = add_game(&mut a.library, "示例游戏")?;
    let mut first = validate_package(&table(dir, "示例.CT", b"<CheatTable v1/>")?, None)?;
    first.retarget(Some(game), None);
    let table_id = a.library.import_package(&first)?;
    let mut second = validate_package(&table(dir, "示例 v2.CT", b"<CheatTable v2/>")?, None)?;
    second.retarget(Some(game), Some(table_id.clone()));
    a.library.import_package(&second)?;

    let folder = dir.path().join("in").join("训练器");
    fs::create_dir_all(folder.join("data"))?;
    fs::write(folder.join("Trainer.exe"), b"MZ trainer")?;
    fs::write(folder.join("data").join("设置.ini"), "[热键]\nF1=无敌")?;
    let mut trainer = validate_package(&folder, None)?;
    trainer.retarget(Some(game), None);
    let trainer_exe = trainer.version().files.iter().find(|f| f.path == "Trainer.exe").unwrap().object_id.clone();
    let trainer_id = a.library.import_package(&trainer)?;
    let trainer_version = a.library.cheat_versions(&trainer_id)?[0].id.clone();

    let entry = |content: &str| game_launcher::catalog::TextEntry {
        category: "金钱".into(),
        name: "加钱".into(),
        content: content.into(),
        usage: "按 ~ 打开控制台".into(),
    };
    let mut text = game_launcher::packages::validate_text("中文秘籍", vec![entry("money 1000")])?;
    text.retarget(Some(game), None);
    let text_id = a.library.import_package(&text)?;
    let parent = a.library.cheat_versions(&text_id)?[0].id.clone();
    let text_edit = a.library.edit_text_version(&text_id, &parent, &[entry("money 9999")])?;
    Ok(Collection {
        game,
        table: table_id,
        trainer: trainer_id,
        trainer_version,
        trainer_exe,
        text: text_id,
        text_edit,
    })
}

#[test]
fn out_of_order_partial_and_repeated_delivery_converges_and_never_opens_incomplete_files() -> Result<()> {
    use game_launcher::Availability;
    let dir = tempdir()?;
    let (mut a, mut b) = (device(dir.path(), "a")?, device(dir.path(), "b")?);
    let c = collect(&dir, &mut a)?;
    a.sync()?;

    // Content first: originals alone never make a resource. One trainer file is held back.
    let held = c.trainer_exe.clone();
    assert!(transport(&a, &b, |p| p.starts_with("Cheats/Objects/") && !p.ends_with(&held))? > 0);
    b.sync()?;
    assert!(b.library.cheat_resources()?.is_empty());

    // Records and a child version before its parent.
    let child = format!("{}.json", c.text_edit);
    transport(&a, &b, |p| {
        p.starts_with("game-launcher-library-v1/")
            || (p.starts_with("Cheats/Resources/") && !p.contains("/versions/"))
            || p.ends_with(&child)
    })?;
    let report = b.sync()?;
    assert_eq!(b.library.cheat_resources()?.len(), 3);
    assert!(b.library.cheat_versions(&c.text)?.is_empty(), "the parent has not arrived");
    assert!(report.waiting > 0);

    // All manifests: the trainer is listed but still syncing and cannot be copied or opened.
    transport(&a, &b, |p| p.contains("/versions/"))?;
    b.sync()?;
    assert_eq!(b.library.cheat_versions(&c.text)?.len(), 2);
    assert_eq!(b.library.cheat_versions(&c.table)?.len(), 2);
    assert_eq!(b.library.cheat_availability(&c.trainer_version)?, Availability::Syncing);
    let error = b.library.create_runtime_copy(&c.trainer, &c.trainer_version).err().unwrap();
    assert!(format!("{error:#}").contains("原件"), "{error:#}");
    let table_version = &b.library.cheat_versions(&c.table)?[1].id;
    assert_eq!(b.library.cheat_availability(table_version)?, Availability::Complete);

    // Everything again, plus a duplicate Drive may create while resolving a conflict.
    transport(&a, &b, |_| true)?;
    let record = files(&b.drive)
        .into_iter()
        .find(|p| p.to_string_lossy().contains(&c.trainer) && !p.to_string_lossy().contains("versions"))
        .unwrap();
    let stray = b.drive.join(&record).with_file_name("copy (1).json");
    fs::copy(b.drive.join(&record), stray)?;
    b.sync()?;
    assert_eq!(b.library.cheat_availability(&c.trainer_version)?, Availability::Complete);
    b.library.create_runtime_copy(&c.trainer, &c.trainer_version)?.discard()?;
    let again = b.sync()?;
    assert_eq!((again.received, again.published, again.waiting), (0, 0, 0));
    assert_eq!(b.library.cheat_resources()?.len(), 3);
    Ok(())
}

#[test]
fn a_damaged_original_is_reported_kept_closed_and_replaced_by_a_later_good_copy() -> Result<()> {
    use game_launcher::Availability;
    let dir = tempdir()?;
    let (mut a, mut b) = (device(dir.path(), "a")?, device(dir.path(), "b")?);
    let c = collect(&dir, &mut a)?;
    a.sync()?;
    transport(&a, &b, |_| true)?;
    let damaged = b.drive.join("Cheats/Objects").join(&c.trainer_exe);
    fs::write(&damaged, b"MZ trunca")?;

    let report = b.sync()?;
    assert!(!report.warnings.is_empty());
    assert_eq!(b.library.cheat_availability(&c.trainer_version)?, Availability::Damaged);
    assert!(b.library.create_runtime_copy(&c.trainer, &c.trainer_version).is_err());
    assert!(b.library.prepare_tool(&c.trainer, &c.trainer_version, &Default::default()).is_err());

    transport(&a, &b, |p| p.ends_with(&c.trainer_exe))?;
    b.sync()?;
    assert_eq!(b.library.cheat_availability(&c.trainer_version)?, Availability::Complete);
    Ok(())
}

#[test]
fn edits_made_offline_are_sent_after_reconnecting_and_local_choices_stay_local() -> Result<()> {
    use game_launcher::catalog::Scope;
    use game_launcher::tools::Timing;
    let dir = tempdir()?;
    let (mut a, mut b) = (device(dir.path(), "a")?, device(dir.path(), "b")?);
    let c = collect(&dir, &mut a)?;
    a.sync()?;
    transport(&a, &b, |_| true)?;
    b.sync()?;

    // A goes offline: the Drive folder disappears. Edits still commit locally.
    let offline = a.drive.with_file_name("GameLauncher-offline");
    fs::rename(&a.drive, &offline)?;
    a.library.update_cheat_source(&c.table, "https://example.com/new-table")?;
    a.library.set_trainer_timing(&c.trainer, Timing::Delay { seconds: 15 })?;
    a.library.set_cheat_default(c.game, Scope::Shared, Some(&c.trainer_version))?;
    let text_version = a.library.cheat_versions(&c.text)?[0].id.clone();
    a.library.set_cheat_default(c.game, Scope::Local, Some(&text_version))?;
    a.library.set_cheat_preference(c.game, true)?;
    let copy = a.library.create_runtime_copy(&c.trainer, &c.trainer_version)?;
    let review = a.library.review_copy(&copy)?;
    a.library.confirm_copy(&copy, &review.fingerprint)?;
    copy.discard()?;
    let engine = dir.path().join("CE").join("cheatengine-x86_64.exe");
    fs::create_dir_all(engine.parent().unwrap())?;
    fs::write(&engine, b"MZ")?;
    a.library.choose_cheat_engine(Some(&engine))?;
    assert!(a.sync().is_err(), "an unreachable Drive folder is an error, not a silent success");

    // Reconnect: the queued edits go out on the next sync.
    fs::rename(&offline, &a.drive)?;
    assert!(a.sync()?.published > 0);
    transport(&a, &b, |_| true)?;
    b.sync()?;

    let table = b.library.cheat_resources()?.into_iter().find(|r| r.id == c.table).unwrap();
    assert_eq!(table.metadata.source_url, "https://example.com/new-table");
    assert_eq!(b.library.trainer_timing(&c.trainer)?, Timing::Delay { seconds: 15 });
    let defaults = b.library.cheat_defaults(c.game)?;
    assert_eq!(defaults.shared.as_deref(), Some(c.trainer_version.as_str()));
    assert_eq!(defaults.local, None, "a local override stays on A");

    // B inherits none of A's trust, paths or launch preference.
    assert!(a.library.inspect_originals(&c.trainer, &c.trainer_version)?);
    assert!(!b.library.inspect_originals(&c.trainer, &c.trainer_version)?);
    let clues = Default::default();
    assert_eq!(b.library.cheat_engine(&clues)?.configured, None);
    let plan = b.library.cheat_plan(c.game)?;
    assert!(!plan.always);
    assert_eq!(plan.tool.unwrap().version, c.trainer_version);

    // Byte-for-byte: originals, history, notes and associations.
    export_all(&a.library, &dir.path().join("out-a"))?;
    export_all(&b.library, &dir.path().join("out-b"))?;
    assert_same_tree(&dir.path().join("out-a"), &dir.path().join("out-b"));
    for resource in a.library.cheat_resources()? {
        let other = b.library.cheat_resources()?.into_iter().find(|r| r.id == resource.id).unwrap();
        assert_eq!(other.metadata, resource.metadata);
        assert_eq!(other.entry_id, resource.entry_id);
        let ids = |l: &Library| -> Vec<(String, String)> {
            l.cheat_versions(&resource.id).unwrap().into_iter()
                .map(|v| (v.id, serde_json::to_string(&v.data).unwrap())).collect()
        };
        assert_eq!(ids(&b.library), ids(&a.library));
    }

    // A change on B travels back, and A's local override survives receiving it.
    b.library.set_cheat_default(c.game, Scope::Shared, None)?;
    b.sync()?;
    transport(&b, &a, |_| true)?;
    a.sync()?;
    let defaults = a.library.cheat_defaults(c.game)?;
    assert_eq!(defaults.shared, None);
    assert_eq!(defaults.local.as_deref(), Some(text_version.as_str()));
    Ok(())
}

#[test]
fn receiving_a_moved_resource_does_not_send_back_its_cleared_default() -> Result<()> {
    use game_launcher::catalog::Scope;
    let dir = tempdir()?;
    let (mut a, mut b) = (device(dir.path(), "a")?, device(dir.path(), "b")?);
    let c = collect(&dir, &mut a)?;
    a.library.set_cheat_default(c.game, Scope::Shared, Some(&c.trainer_version))?;
    a.sync()?;
    transport(&a, &b, |_| true)?;
    b.sync()?;

    // A moves the trainer to another game, which clears the default, then picks a new one.
    let other = add_game(&mut a.library, "另一款游戏")?;
    a.library.associate_cheat(&c.trainer, Some(other))?;
    let text_version = a.library.cheat_versions(&c.text)?[0].id.clone();
    a.library.set_cheat_default(c.game, Scope::Shared, Some(&text_version))?;
    a.sync()?;
    transport(&a, &b, |_| true)?;
    b.sync()?;
    assert_eq!(b.library.cheat_defaults(c.game)?.shared.as_deref(), Some(text_version.as_str()));

    transport(&b, &a, |_| true)?;
    a.sync()?;
    assert_eq!(a.library.cheat_defaults(c.game)?.shared.as_deref(), Some(text_version.as_str()));
    Ok(())
}

#[test]
fn a_damaged_copy_on_drive_is_rewritten_by_the_device_that_has_the_original() -> Result<()> {
    use game_launcher::Availability;
    let dir = tempdir()?;
    let (mut a, mut b) = (device(dir.path(), "a")?, device(dir.path(), "b")?);
    let c = collect(&dir, &mut a)?;
    a.sync()?;
    // A partial upload reaches A's own folder after A published it.
    let object = a.drive.join("Cheats/Objects").join(&c.trainer_exe);
    fs::write(&object, b"MZ")?;
    let manifest = files(&a.drive).into_iter().find(|p| p.ends_with(format!("{}.json", c.trainer_version))).unwrap();
    fs::write(a.drive.join(&manifest), b"{")?;
    a.sync()?;
    transport(&a, &b, |_| true)?;
    b.sync()?;
    assert_eq!(b.library.cheat_availability(&c.trainer_version)?, Availability::Complete);
    Ok(())
}

#[test]
fn a_bad_manifest_is_skipped_without_stopping_the_rest() -> Result<()> {
    let dir = tempdir()?;
    let (mut a, mut b) = (device(dir.path(), "a")?, device(dir.path(), "b")?);
    let c = collect(&dir, &mut a)?;
    a.sync()?;
    transport(&a, &b, |_| true)?;
    // A forged child of the table whose parent belongs to the trainer.
    let versions = b.drive.join("Cheats/Resources").join(&c.table).join("versions");
    let source = fs::read_dir(&versions)?.next().unwrap()?.path();
    let mut record: serde_json::Value = serde_json::from_slice(&fs::read(&source)?)?;
    record["data"]["parent_id"] = c.trainer_version.clone().into();
    record["data"]["personal"] = true.into();
    fs::write(versions.join(format!("{}.json", "f".repeat(32))), record.to_string())?;

    let report = b.sync()?;
    assert!(!report.warnings.is_empty() || report.waiting > 0);
    assert_eq!(b.library.cheat_versions(&c.table)?.len(), 2);
    assert_eq!(b.library.cheat_versions(&c.text)?.len(), 2);
    Ok(())
}
