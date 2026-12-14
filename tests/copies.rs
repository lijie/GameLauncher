#![cfg(windows)]
use anyhow::Result;
use game_launcher::{
    Library,
    packages::{RuntimeCopy, validate_package},
};
use std::{fs, path::Path};
use tempfile::tempdir;

fn import(
    db: &mut Library,
    path: &Path,
    entry: Option<&str>,
) -> Result<(String, String, RuntimeCopy)> {
    let id = db.import_package(&validate_package(path, entry)?)?;
    let version = db.cheat_versions(&id)?.pop().unwrap().id;
    let copy = db.create_runtime_copy(&id, &version)?;
    Ok((id, version, copy))
}

#[test]
fn missing_entry_is_visible_but_cannot_be_confirmed_saved_or_opened() -> Result<()> {
    let dir = tempdir()?;
    let mut db = Library::open(dir.path())?;
    let table = dir.path().join("a.ct");
    fs::write(&table, "abc")?;
    let (id, _, copy) = import(&mut db, &table, None)?;
    let before = db.review_copy(&copy)?;
    db.confirm_copy(&copy, &before.fingerprint)?;
    fs::remove_file(copy.directory().join("a.ct"))?;
    let review = db.review_copy(&copy)?;
    assert_eq!(review.removed, ["a.ct"]);
    assert!(!review.trusted);
    assert!(db.confirm_copy(&copy, &review.fingerprint).is_err());
    assert!(db.verified_entry(&copy).is_err());
    assert!(
        db.save_personal_version(&copy, &review.fingerprint, &[])
            .is_err()
    );
    assert_eq!(db.cheat_versions(&id)?.len(), 1);
    Ok(())
}

#[test]
fn table_trust_follows_bytes_across_renames_notes_and_reopening_but_not_exports() -> Result<()> {
    let dir = tempdir()?;
    let root = dir.path();
    let mut db = Library::open(root)?;
    let table = root.join("原名.ct");
    fs::write(&table, "abc")?;
    let (id, version, copy) = import(&mut db, &table, None)?;
    let hash = db.review_copy(&copy)?.fingerprint;
    assert_eq!(
        hash,
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    assert!(db.verified_entry(&copy).is_err());
    db.confirm_copy(&copy, &hash)?;
    let out = root.join("out");
    db.export_package(&id, Some(&version), &out)?;
    let mut other = Library::open(&root.join("other"))?;
    let (_, _, foreign) = import(&mut other, &out, None)?;
    assert!(!other.review_copy(&foreign)?.trusted);
    let moved = root.join("moved");
    fs::create_dir(&moved)?;
    fs::rename(table, moved.join("新名.ct"))?;
    let manifest = serde_json::json!({"name":"改名","schemaVersion":1,"type":"ct","files":["新名.ct"],
        "entry":"新名.ct","notes":"中文备注","author":"甲","sourceUrl":"https://example.org"});
    fs::write(moved.join("manifest.json"), manifest.to_string())?;
    drop(db);
    let mut db = Library::open(root)?;
    let (_, _, renamed) = import(&mut db, &moved, None)?;
    let review = db.review_copy(&renamed)?;
    assert_eq!(review.metadata.notes, "中文备注");
    assert_eq!(review.metadata.author, "甲");
    assert_eq!(review.metadata.source_url, "https://example.org");
    assert_eq!(review.entry, "新名.ct");
    let path = db.verified_entry(&renamed)?;
    fs::write(path, "xyz")?;
    assert!(db.verified_entry(&renamed).is_err());
    assert!(db.confirm_copy(&renamed, &hash).is_err());
    assert_eq!(fs::read(db.verified_entry(&copy)?)?, b"abc");
    db.revoke_trust(&hash)?;
    assert!(db.verified_entry(&copy).is_err());
    Ok(())
}

#[test]
fn trainer_trust_covers_entry_paths_and_all_dependencies() -> Result<()> {
    let dir = tempdir()?;
    let mut db = Library::open(dir.path())?;
    let folder = dir.path().join("trainer");
    fs::create_dir_all(folder.join("bin"))?;
    for path in ["a.exe", "b.exe", "bin/配套.dll"] {
        fs::write(folder.join(path), "sample")?;
    }
    let (_, _, a) = import(&mut db, &folder, Some("a.exe"))?;
    let hash = db.review_copy(&a)?.fingerprint;
    db.confirm_copy(&a, &hash)?;
    let (_, _, b) = import(&mut db, &folder, Some("b.exe"))?;
    assert!(db.verified_entry(&b).is_err());
    let dep = a.directory().join("bin/配套.dll");
    fs::write(&dep, "update")?;
    assert!(db.verified_entry(&a).is_err());
    fs::write(&dep, "sample")?;
    db.verified_entry(&a)?;
    fs::rename(&dep, a.directory().join("renamed.dll"))?;
    assert!(db.verified_entry(&a).is_err());
    fs::rename(a.directory().join("renamed.dll"), &dep)?;
    fs::write(a.directory().join("run.log"), "local")?;
    assert!(db.verified_entry(&a).is_err());
    fs::remove_file(a.directory().join("run.log"))?;
    fs::hard_link(&dep, dir.path().join("alias"))?;
    assert!(db.review_copy(&a).is_err());
    Ok(())
}

#[test]
fn standalone_trainer_rename_preserves_trust_without_granting_table_trust() -> Result<()> {
    let dir = tempdir()?;
    let mut db = Library::open(dir.path())?;
    let path = dir.path().join("a.exe");
    fs::write(&path, "abc")?;
    let (_, _, a) = import(&mut db, &path, None)?;
    db.confirm_copy(&a, &db.review_copy(&a)?.fingerprint)?;
    let renamed = dir.path().join("b.exe");
    fs::rename(path, &renamed)?;
    let (_, _, b) = import(&mut db, &renamed, None)?;
    db.verified_entry(&b)?;
    let table = dir.path().join("b.ct");
    fs::rename(renamed, &table)?;
    let (_, _, ct) = import(&mut db, &table, None)?;
    assert!(db.verified_entry(&ct).is_err());
    Ok(())
}

#[test]
fn personal_version_keeps_only_selected_changes_and_restores_untouched_parent() -> Result<()> {
    let dir = tempdir()?;
    let mut db = Library::open(dir.path())?;
    let table = dir.path().join("a.ct");
    fs::write(&table, "parent")?;
    let (id, version, copy) = import(&mut db, &table, None)?;
    let before = db.review_copy(&copy)?.fingerprint;
    db.confirm_copy(&copy, &before)?;
    let root = copy.directory().to_owned();
    fs::write(root.join("a.ct"), "edited")?;
    for path in ["run.log", "README.md", "settings.tmp", "new.dll"] {
        fs::write(root.join(path), "added")?;
    }
    let review = db.review_copy(&copy)?;
    assert_eq!(review.modified, ["a.ct"]);
    assert_eq!(
        review.added,
        ["README.md", "new.dll", "run.log", "settings.tmp"]
    );
    assert!(db.save_personal_version(&copy, &before, &[]).is_err());
    assert!(
        db.save_personal_version(&copy, &review.fingerprint, &["run.log"])
            .is_err()
    );
    assert_eq!(db.cheat_versions(&id)?.len(), 1);
    let saved = db.save_personal_version(&copy, &review.fingerprint, &["new.dll"])?;
    copy.discard()?;
    assert!(!root.exists());
    let versions = db.cheat_versions(&id)?;
    assert_eq!(versions.len(), 2);
    assert!(versions[1].data.personal);
    assert_eq!(versions[1].data.parent_id.as_ref(), Some(&version));
    let child = db.create_runtime_copy(&id, &saved)?;
    assert!(db.verified_entry(&child).is_err());
    assert_eq!(fs::read(child.directory().join("a.ct"))?, b"edited");
    assert_eq!(fs::read(child.directory().join("new.dll"))?, b"added");
    assert_eq!(fs::read_dir(child.directory())?.count(), 2);
    let restored = db.restore_parent_copy(&child)?;
    assert_eq!(fs::read(db.verified_entry(&restored)?)?, b"parent");
    assert_eq!(fs::read_dir(restored.directory())?.count(), 1);
    assert_eq!(fs::read(table)?, b"parent");
    fs::write(restored.directory().join("a.ct"), "discard")?;
    restored.discard()?;
    let out = dir.path().join("original");
    db.export_package(&id, Some(&version), &out)?;
    assert_eq!(fs::read(out.join("a.ct"))?, b"parent");
    assert!(!out.join("run.log").exists());
    Ok(())
}

#[test]
fn text_has_no_runtime_copy() -> Result<()> {
    let dir = tempdir()?;
    let mut db = Library::open(dir.path())?;
    let text = dir.path().join("说明.txt");
    fs::write(&text, "说明")?;
    let id = db.import_package(&validate_package(&text, None)?)?;
    assert!(
        db.create_runtime_copy(&id, &db.cheat_versions(&id)?[0].id)
            .is_err()
    );
    Ok(())
}
