#![cfg(windows)]
//! Ticket 06: drop previews, entry choice, revision and text editing.
use anyhow::Result;
use game_launcher::{
    Library,
    catalog::TextEntry,
    packages::{EntryRequired, Revision, validate_package, validate_text},
};
use std::fs;
use tempfile::tempdir;

#[test]
fn multiple_entries_require_an_explicit_choice_and_list_every_candidate() -> Result<()> {
    let dir = tempdir()?;
    let tree = dir.path().join("工具");
    fs::create_dir_all(tree.join("bin"))?;
    fs::write(tree.join("bin/b.exe"), "inert")?;
    fs::write(tree.join("a.CT"), "inert")?;
    fs::write(tree.join("说明.txt"), "inert")?;
    let error = validate_package(&tree, None).err().unwrap();
    let required = error.downcast_ref::<EntryRequired>().expect("entry choice");
    assert_eq!(required.candidates, ["a.CT", "bin/b.exe"]);
    assert!(required.files.contains(&"说明.txt".to_owned()));
    assert!(validate_package(&tree, Some("说明.txt")).is_err());
    assert!(validate_package(&tree, Some("missing.exe")).is_err());
    let package = validate_package(&tree, Some("bin/b.exe"))?;
    assert_eq!(package.version().entry_path.as_deref(), Some("bin/b.exe"));
    Ok(())
}

#[test]
fn corrupt_zip_explains_the_archive_problem() -> Result<()> {
    let dir = tempdir()?;
    let path = dir.path().join("坏.zip");
    fs::write(&path, b"PK\x03\x04 truncated")?;
    let message = format!("{:#}", validate_package(&path, None).err().unwrap());
    assert!(message.contains("ZIP 压缩包已损坏"), "{message}");
    Ok(())
}

#[test]
fn internet_shortcut_imports_as_a_link_without_opening_it() -> Result<()> {
    let dir = tempdir()?;
    let path = dir.path().join("作者主页.url");
    fs::write(
        &path,
        "[InternetShortcut]\r\nURL=https://example.org/table\r\nIconFile=C:\\x.ico\r\n",
    )?;
    let package = validate_package(&path, None)?;
    assert_eq!(package.metadata().source_url, "https://example.org/table");
    assert_eq!(package.metadata().name, "作者主页");
    fs::write(
        &path,
        "[InternetShortcut]\r\nURL=file:///C:/Windows/calc.exe\r\n",
    )?;
    assert!(validate_package(&path, None).is_err());
    Ok(())
}

#[test]
fn revision_changes_metadata_and_source_and_keeps_content() -> Result<()> {
    let dir = tempdir()?;
    let path = dir.path().join("表.ct");
    fs::write(&path, "inert")?;
    let mut package = validate_package(&path, None)?;
    let fingerprint = package.fingerprint();
    package.revise(Revision {
        name: "修订名".into(),
        author: "作者".into(),
        source_url: "https://example.org/修订".into(),
        release: "1.2".into(),
        game_version: "1.03".into(),
        channel: "Steam".into(),
        notes: "备注".into(),
        ..Revision::from(&package)
    })?;
    assert_eq!(package.fingerprint(), fingerprint);
    assert_eq!(package.metadata().name, "修订名");
    assert_eq!(package.version().release, "1.2");
    let bad = Revision {
        source_url: "javascript:alert(1)".into(),
        ..Revision::from(&package)
    };
    assert!(package.revise(bad).is_err());
    assert_eq!(package.metadata().source_url, "https://example.org/修订");
    let mut db = Library::open(dir.path())?;
    let id = db.import_package(&package)?;
    let resource = db.cheat_resources()?.remove(0);
    assert_eq!(resource.id, id);
    assert_eq!(resource.metadata.author, "作者");
    assert_eq!(
        db.cheat_versions(&id)?[0]
            .data
            .imported_metadata
            .as_ref()
            .unwrap()
            .name,
        "修订名"
    );
    Ok(())
}

#[test]
fn duplicates_are_reported_before_import() -> Result<()> {
    let dir = tempdir()?;
    let mut db = Library::open(dir.path())?;
    let path = dir.path().join("表.ct");
    fs::write(&path, "inert")?;
    let package = validate_package(&path, None)?;
    assert!(db.package_duplicates(&package)?.is_empty());
    let id = db.import_package(&package)?;
    let renamed = dir.path().join("改名.ct");
    fs::write(&renamed, "inert")?;
    let duplicates = db.package_duplicates(&validate_package(&renamed, None)?)?;
    assert_eq!(duplicates.len(), 1);
    assert_eq!(duplicates[0].resource_id, id);
    assert_eq!(duplicates[0].shared_files, 1);
    assert!(!duplicates[0].identical);
    assert!(db.package_duplicates(&package)?[0].identical);
    Ok(())
}

fn entry(category: &str, name: &str, content: &str) -> TextEntry {
    TextEntry {
        category: category.into(),
        name: name.into(),
        content: content.into(),
        usage: "控制台输入\n回车确认".into(),
    }
}

#[test]
fn chinese_multiline_text_survives_edit_and_reopen_as_a_personal_version() -> Result<()> {
    let dir = tempdir()?;
    let entries = vec![
        entry("金钱", "加钱", "give gold 1000\n give gold 2000"),
        entry("", "无敌", "god"),
    ];
    let mut db = Library::open(dir.path())?;
    let id = db.import_package(&validate_text("中文秘籍", entries.clone())?)?;
    assert!(validate_text("空", vec![entry("", "空", " \n ")]).is_err());
    let original = db.cheat_versions(&id)?.remove(0);
    assert_eq!(original.data.text_entries, entries);
    let mut edited = entries.clone();
    edited[1].category = "战斗".into();
    edited.push(entry("战斗", "秒杀", "kill all\r\n# 注释 & echo"));
    let personal = db.edit_text_version(&id, &original.id, &edited)?;
    assert_eq!(
        db.edit_text_version(&id, &original.id, &entries)?,
        original.id
    );
    assert!(db.edit_text_version(&id, &original.id, &[]).is_err());
    drop(db);
    let db = Library::open(dir.path())?;
    let versions = db.cheat_versions(&id)?;
    assert_eq!(versions.len(), 2);
    let reopened = versions.iter().find(|v| v.id == personal).unwrap();
    assert_eq!(reopened.data.text_entries, edited);
    assert!(reopened.data.personal);
    assert_eq!(
        reopened.data.parent_id.as_deref(),
        Some(original.id.as_str())
    );
    assert_eq!(versions[0].data.text_entries, entries);
    Ok(())
}

#[test]
fn manifest_contract_is_unchanged_and_non_utf8_text_names_the_encoding() -> Result<()> {
    let dir = tempdir()?;
    let path = dir.path().join("manifest.json");
    fs::write(
        &path,
        r#"{"schemaVersion":1,"name":"旧清单","type":"link","files":[],"sourceUrl":"https://example.org","authorUrl":"mailto:author@example.org"}"#,
    )?;
    let package = validate_package(&path, None)?;
    assert_eq!(package.metadata().author_url, "mailto:author@example.org");
    let gbk = dir.path().join("秘籍.txt");
    fs::write(&gbk, [0xD6, 0xD0, 0xCE, 0xC4])?;
    let message = format!("{:#}", validate_package(&gbk, None).err().unwrap());
    assert!(message.contains("UTF-8"), "{message}");
    Ok(())
}
