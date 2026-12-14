#![cfg(windows)]
use anyhow::Result;
use game_launcher::{Library, packages::validate_package};
use std::fs;
use tempfile::tempdir;

#[test]
fn table_round_trip_is_offline_and_idempotent() -> Result<()> {
    let dir = tempdir()?;
    let root = dir.path();
    let table = root.join("原名.CT");
    fs::write(&table, b"abc")?;
    let package = validate_package(&table, None)?;
    let mut db = Library::open(root)?;
    let id = db.import_package(&package)?;
    assert_eq!(id, db.import_package(&package)?);
    assert_eq!(db.cheat_resources()?.len(), 1);
    let versions = db.cheat_versions(&id)?;
    assert_eq!(versions.len(), 1);
    assert_eq!(
        versions[0].data.files[0].object_id,
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    fs::remove_file(table)?;
    let out = root.join("out");
    db.export_package(&id, Some(&versions[0].id), &out)?;
    assert_eq!(fs::read(out.join("原名.CT"))?, b"abc");
    let copy = validate_package(&out.join("manifest.json"), None)?;
    assert_eq!(id, db.import_package(&copy)?);
    Ok(())
}

fn assert_manifest_fields(expected: &serde_json::Value, exported: &serde_json::Value) {
    for (k, value) in expected.as_object().unwrap() {
        assert_eq!(&exported[k], value, "{k}");
    }
}

#[test]
fn manifest_preserves_distinct_metadata_for_shared_content() -> Result<()> {
    let dir = tempdir()?;
    let root = dir.path();
    let mut db = Library::open(root)?;
    let path = root.join("manifest.json");
    fs::create_dir(root.join("bin"))?;
    fs::write(root.join("bin/训练.exe"), [0, 255, 2])?;
    fs::write(root.join("说明.ini"), "配置")?;
    fs::write(root.join("README.md"), "说明正文")?;
    let mut keys = vec![];
    for author in ["甲", "乙"] {
        let m = serde_json::json!({"schemaVersion":1,"name":"示例","type":"trainer","author":author,
            "game":{"name":"示例游戏","channel":"Steam","version":"1.03"},
            "sourceUrl":"https://example.org","resourceVersion":"2","originalName":"原始.zip",
            "files":["bin/训练.exe","说明.ini"],"entry":"bin/训练.exe","compatibility":"unverified",
            "features":[{"original":"Test","zh":"测试","hotkey":"F2","note":"备注","source":"README.md"}]});
        fs::write(&path, m.to_string())?;
        let id = db.import_package(&validate_package(&path, None)?)?;
        let v = db.cheat_versions(&id)?.remove(0);
        keys.push(v.data.files[0].object_id.clone());
        let out = root.join(author);
        db.export_package(&id, Some(&v.id), &out)?;
        assert_eq!(fs::read(out.join("bin/训练.exe"))?, [0, 255, 2]);
        assert_eq!(fs::read_to_string(out.join("说明.ini"))?, "配置");
        assert_eq!(fs::read_to_string(out.join("README.md"))?, "说明正文");
        let exported: serde_json::Value =
            serde_json::from_slice(&fs::read(out.join("manifest.json"))?)?;
        assert_manifest_fields(&m, &exported);
    }
    assert_eq!(keys[0], keys[1]);
    assert_eq!(db.cheat_resources()?.len(), 2);
    Ok(())
}

#[test]
fn invalid_packages_are_rejected_before_import() -> Result<()> {
    let dir = tempdir()?;
    let root = dir.path().join("pkg");
    fs::create_dir(&root)?;
    fs::write(dir.path().join("escape.ct"), "outside")?;
    fs::write(root.join("a.ct"), "fixture")?;
    let path = root.join("manifest.json");
    for patch in [
        r#"{"files":["../escape.ct"],"entry":"../escape.ct"}"#,
        r#"{"files":["a.ct","A.CT"]}"#,
        r#"{"files":["a.ct","a.ct"]}"#,
        r#"{"entry":"other.ct"}"#,
        r#"{"entry":null}"#,
        r#"{"schemaVersion":2}"#,
        r#"{"trusted":true}"#,
        r#"{"autoRun":true}"#,
        r#"{"compatibility":"verified"}"#,
        r#"{"type":"trainer"}"#,
        r#"{"type":"link"}"#,
        r#"{"type":"text"}"#,
    ] {
        let mut m = serde_json::json!({"schemaVersion":1,"name":"样本","type":"ct","files":["a.ct"],"entry":"a.ct"});
        m.as_object_mut().unwrap().extend(serde_json::from_str::<
            serde_json::Map<String, serde_json::Value>,
        >(patch)?);
        fs::write(&path, m.to_string())?;
        assert!(validate_package(&path, None).is_err(), "{patch}");
    }
    Ok(())
}

#[test]
fn raw_inputs_support_entry_selection_text_and_link_completion() -> Result<()> {
    let dir = tempdir()?;
    let mut db = Library::open(dir.path())?;
    let tree = dir.path().join("工具");
    fs::create_dir_all(tree.join("deps"))?;
    fs::write(tree.join("a.exe"), "inert")?;
    fs::write(tree.join("b.exe"), "inert")?;
    fs::write(tree.join("deps/配置.ini"), "中文")?;
    for private in [
        "run.log",
        "run.log.1",
        ".env.local",
        "credentials.ini",
        "cache/data",
        "machine.json",
    ] {
        fs::create_dir_all(tree.join(private).parent().unwrap())?;
        fs::write(tree.join(private), "private")?;
    }
    assert!(validate_package(&tree, None).is_err());
    let id = db.import_package(&validate_package(&tree, Some("b.exe"))?)?;
    let v = db.cheat_versions(&id)?.remove(0);
    assert_eq!(v.data.files.len(), 3);
    assert_eq!(v.data.entry_path.as_deref(), Some("b.exe"));
    let txt = dir.path().join("秘籍.txt");
    fs::write(&txt, "中文\r\n说明")?;
    let id = db.import_package(&validate_package(&txt, None)?)?;
    let v = db.cheat_versions(&id)?.remove(0);
    assert_eq!(v.data.text_entries[0].content, "中文\r\n说明");
    let out = dir.path().join("export");
    db.export_package(&id, Some(&v.id), &out)?;
    assert_eq!(fs::read(out.join("秘籍.txt"))?, fs::read(txt)?);
    let path = tree.join("manifest.json");
    fs::write(
        &path,
        r#"{"schemaVersion":1,"name":"来源","type":"link","files":[],"sourceUrl":"https://example.org"}"#,
    )?;
    let id = db.import_package(&validate_package(&path, None)?)?;
    let m = serde_json::json!({"schemaVersion":1,"name":"补件","type":"trainer","files":["a.exe"],"entry":"a.exe","resourceId":id});
    fs::write(&path, m.to_string())?;
    let p = validate_package(&path, None)?;
    for _ in 0..2 {
        assert_eq!(db.import_package(&p)?, id);
    }
    assert_eq!(db.cheat_versions(&id)?.len(), 1);
    let completed = dir.path().join("completed");
    db.export_package(&id, Some(&db.cheat_versions(&id)?[0].id), &completed)?;
    let restored = validate_package(&completed, None)?;
    assert_eq!(restored.metadata().source_url, "https://example.org");
    assert_eq!(db.import_package(&restored)?, id);
    assert_eq!(
        db.cheat_resources()?.last().unwrap().metadata.source_url,
        "https://example.org"
    );
    Ok(())
}

#[test]
fn zip_import_checks_the_entire_archive_and_never_extracts_beside_it() -> Result<()> {
    use std::io::Write;
    use zip::{ZipWriter, write::SimpleFileOptions};
    let dir = tempdir()?;
    let root = dir.path();
    let mut db = Library::open(root)?;
    let path = root.join("资料.zip");
    for extra in [
        "data/说明.ini",
        "../outside",
        "A.EXE",
        "link",
        "bad:stream",
        "NUL.txt",
        "cache/../x",
    ] {
        let mut zip = ZipWriter::new(fs::File::create(&path)?);
        let options = SimpleFileOptions::default();
        zip.start_file("a.exe", options)?;
        zip.write_all(b"inert")?;
        if extra == "link" {
            zip.add_symlink(extra, "a.exe", options)?;
        } else {
            zip.start_file(extra, options)?;
            zip.write_all(b"original")?;
        }
        zip.finish()?;
        let result = validate_package(&path, None);
        if extra == "data/说明.ini" {
            let id = db.import_package(&result?)?;
            let version = db.cheat_versions(&id)?.remove(0);
            let out = root.join("out");
            db.export_package(&id, Some(&version.id), &out)?;
            assert_eq!(fs::read(out.join(extra))?, b"original");
            assert!(!root.join("a.exe").exists());
        } else {
            assert!(result.is_err(), "{extra}");
        }
    }
    fs::write(&path, b"PK truncated")?;
    assert!(validate_package(&path, None).is_err());
    Ok(())
}

#[test]
fn interrupted_publication_leaves_no_partial_resource_or_export() -> Result<()> {
    let dir = tempdir()?;
    let root = dir.path();
    let mut db = Library::open(root)?;
    let path = root.join("例.exe");
    fs::write(&path, b"inert")?;
    let package = validate_package(&path, None)?;
    let fault = rusqlite::Connection::open(root.join("library.sqlite3"))?;
    fault.execute_batch("CREATE TRIGGER interrupt BEFORE INSERT ON cheat_versions BEGIN SELECT RAISE(ABORT,'interrupted'); END;")?;
    assert!(db.import_package(&package).is_err());
    assert!(db.cheat_resources()?.is_empty());
    fault.execute_batch("DROP TRIGGER interrupt")?;
    let id = db.import_package(&package)?;
    let mut version = db.cheat_versions(&id)?.remove(0).data;
    version.files.push(game_launcher::catalog::FileRef {
        path: "missing".into(),
        object_id: "missing".into(),
    });
    let broken = db.append_cheat_version(&id, game_launcher::catalog::Kind::Trainer, &version)?;
    let out = root.join("unfinished");
    assert!(db.export_package(&id, Some(&broken), &out).is_err());
    assert!(!out.try_exists()?);
    let alias = root.join("alias.exe");
    fs::hard_link(&path, &alias)?;
    assert!(validate_package(&alias, None).is_err());
    Ok(())
}

#[test]
fn link_and_structured_text_are_portable_without_local_ids() -> Result<()> {
    let dir = tempdir()?;
    let mut db = Library::open(dir.path())?;
    let manifest = dir.path().join("manifest.json");
    for m in [
        serde_json::json!({"schemaVersion":1,"name":"网页","type":"link","files":[],"sourceUrl":"https://example.org","instructions":"仅收藏"}),
        serde_json::json!({"schemaVersion":1,"name":"秘籍","type":"text","files":[],"entries":[{"category":"分类","name":"名称","content":"第一行\n第二行","usage":"用法"}]}),
    ] {
        fs::write(&manifest, m.to_string())?;
        let id = db.import_package(&validate_package(&manifest, None)?)?;
        let out = dir.path().join(&id);
        let versions = db.cheat_versions(&id)?;
        let version = if m["type"] == "link" {
            None
        } else {
            Some(versions[0].id.as_str())
        };
        db.export_package(&id, version, &out)?;
        let exported: serde_json::Value =
            serde_json::from_slice(&fs::read(out.join("manifest.json"))?)?;
        assert_manifest_fields(&m, &exported);
        assert!(exported.get("resourceId").is_none() && exported.get("gameId").is_none());
        assert_eq!(db.import_package(&validate_package(&out, None)?)?, id);
        assert!(db.export_package(&id, version, &out).is_err());
    }
    Ok(())
}

#[test]
fn oversized_zip_is_rejected_even_with_consistent_size_headers() -> Result<()> {
    use std::io::{Cursor, Write};
    let dir = tempdir()?;
    let path = dir.path().join("large.zip");
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    zip.start_file("inert.exe", zip::write::SimpleFileOptions::default())?;
    zip.write_all(b"sample")?;
    let mut bytes = zip.finish()?.into_inner();
    let central = bytes.windows(4).position(|s| s == b"PK\x01\x02").unwrap();
    for offset in [22, central + 24] {
        bytes[offset..offset + 4].copy_from_slice(&268435457u32.to_le_bytes());
    }
    fs::write(&path, bytes)?;
    assert!(validate_package(&path, None).is_err());
    Ok(())
}

#[test]
fn text_that_cannot_fit_a_portable_manifest_is_rejected_before_publication() -> Result<()> {
    let root = tempdir()?;
    let path = root.path().join("large.txt");
    fs::write(&path, vec![b'a'; 4 * 1024 * 1024])?;
    assert!(validate_package(&path, None).is_err());
    Ok(())
}

#[test]
fn explicit_game_and_resource_ids_append_without_retargeting_or_changing_defaults() -> Result<()> {
    use game_launcher::{Installation, catalog::Scope};
    let dir = tempdir()?;
    let root = dir.path();
    let mut db = Library::open(root)?;
    let mut add = || {
        db.add(
            "同名".into(),
            Installation {
                executable: std::env::current_exe()?,
                args: vec![],
                working_directory: None,
                save_directory: None,
            },
            None,
        )
    };
    let first = add()?.id;
    let other = add()?.id;
    let path = root.join("manifest.json");
    let mut m = serde_json::json!({"schemaVersion":1,"gameId":first,"name":"示例","type":"ct","entry":"a.ct","files":["a.ct"]});
    fs::write(root.join("a.ct"), b"original")?;
    fs::write(&path, m.to_string())?;
    let id = db.import_package(&validate_package(&path, None)?)?;
    let original = db.cheat_versions(&id)?.remove(0).id;
    db.set_cheat_default(first, Scope::Shared, Some(&original))?;
    m["resourceId"] = id.clone().into();
    fs::write(root.join("a.ct"), b"second")?;
    for game in [first, first, other] {
        m["gameId"] = game.into();
        fs::write(&path, m.to_string())?;
        let result = db.import_package(&validate_package(&path, None)?);
        assert_eq!(result.is_ok(), game == first);
    }
    let versions = db.cheat_versions(&id)?;
    assert_eq!(versions.len(), 2);
    assert_eq!(db.cheat_defaults(first)?.shared, Some(original));
    let out = root.join("transfer");
    db.export_package(&id, Some(&versions[1].id), &out)?;
    let mut fresh = Library::open(&root.join("offline"))?;
    let imported = fresh.import_package(&validate_package(&out, None)?)?;
    assert!(fresh.cheat_resources()?[0].entry_id.is_none());
    assert_eq!(fresh.cheat_versions(&imported)?[0].data, versions[1].data);
    Ok(())
}
