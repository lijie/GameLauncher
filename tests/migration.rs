#![cfg(windows)]
//! Migration exports of one resource, one game or the whole library, imported offline into a
//! clean library: content fingerprints, Chinese text, history, associations and defaults come
//! back under the same IDs, and local trust never travels.
use anyhow::Result;
use game_launcher::{
    Installation, Library,
    catalog::{Feature, Scope, TextEntry},
    packages::{
        migration::{ExportScope, INDEX},
        validate_package, validate_text,
    },
    tools::Timing,
};
use std::fs;
use std::path::{Path, PathBuf};
use tempfile::{TempDir, tempdir};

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

fn package(dir: &Path, manifest: serde_json::Value, files: &[(&str, &[u8])]) -> Result<PathBuf> {
    fs::create_dir_all(dir)?;
    for (path, bytes) in files {
        let path = dir.join(path);
        fs::create_dir_all(path.parent().unwrap())?;
        fs::write(path, bytes)?;
    }
    fs::write(dir.join("manifest.json"), manifest.to_string())?;
    Ok(dir.join("manifest.json"))
}

/// The library on machine A: two releases of a table, a Trainer folder with a support file, a
/// Chinese text cheat with a personal edit, an unlinked source link and a resource in the trash.
struct Source {
    library: Library,
    game: i64,
    other_game: i64,
    table: String,
    table_v1: String,
    table_v2: String,
    trainer: String,
    text: String,
    text_edit: String,
    link: String,
    trashed: String,
}

fn source(dir: &TempDir) -> Result<Source> {
    let root = dir.path().join("a");
    let mut library = Library::open(&root.join("data"))?;
    let game = add_game(&mut library, "示例游戏")?;
    let other_game = add_game(&mut library, "另一款游戏")?;
    let features = serde_json::json!([{"original":"Infinite HP","zh":"无限生命","hotkey":"Num 1",
        "note":"待核实","source":"README.md"}]);
    let v1 = package(
        &root.join("ct1"),
        serde_json::json!({"schemaVersion":1,"name":"示例表","type":"ct","author":"甲作者",
            "authorUrl":"https://author.example","sourceUrl":"https://example.org/表",
            "resourceVersion":"1.0","game":{"name":"示例游戏","channel":"Steam","version":"1.02"},
            "files":["示例.CT"],"entry":"示例.CT","features":features,"tags":["推荐"]}),
        &[("示例.CT", "<CheatTable>一</CheatTable>".as_bytes()), ("README.md", "原始说明".as_bytes())],
    )?;
    let mut first = validate_package(&v1, None)?;
    first.retarget(Some(game), None);
    let imported = library.import_cheat(&first)?;
    let table = imported.resource_id;
    let table_v1 = imported.version_id.unwrap();
    let v2 = package(
        &root.join("ct2"),
        serde_json::json!({"schemaVersion":1,"name":"示例表","type":"ct","author":"甲作者",
            "resourceVersion":"2.0","game":{"name":"示例游戏","channel":"Steam","version":"1.03"},
            "files":["示例.CT"],"entry":"示例.CT"}),
        &[("示例.CT", "<CheatTable>二</CheatTable>".as_bytes())],
    )?;
    let mut second = validate_package(&v2, None)?;
    second.retarget(Some(game), Some(table.clone()));
    let table_v2 = library.import_cheat(&second)?.version_id.unwrap();
    library.edit_cheat_notes(
        &table_v1,
        "先开游戏再激活",
        &[Feature {
            original: "Infinite HP".into(),
            zh: "无限生命值".into(),
            hotkey: "F1".into(),
            note: "已改快捷键".into(),
            source: "README.md".into(),
        }],
    )?;
    library.set_cheat_default(game, Scope::Shared, Some(&table_v1))?;
    library.set_cheat_default(game, Scope::Local, Some(&table_v2))?;

    let t = package(
        &root.join("trainer"),
        serde_json::json!({"schemaVersion":1,"name":"示例修改器","type":"trainer","author":"乙",
            "resourceVersion":"v3","files":["修改器.exe","data/设置.ini"],"entry":"修改器.exe"}),
        &[("修改器.exe", &[0x4d, 0x5a, 0, 1]), ("data/设置.ini", "语言=中文".as_bytes())],
    )?;
    let mut trainer_package = validate_package(&t, None)?;
    trainer_package.retarget(Some(game), None);
    let trainer = library.import_package(&trainer_package)?;
    library.set_trainer_timing(&trainer, Timing::Delay { seconds: 5 })?;

    let entry = |content: &str| TextEntry {
        category: "金钱".into(),
        name: "加钱".into(),
        content: content.into(),
        usage: "按 ~ 打开控制台".into(),
    };
    let mut text_package = validate_text("中文秘籍", vec![entry("money 1000")])?;
    text_package.retarget(Some(other_game), None);
    let text = library.import_package(&text_package)?;
    let text_parent = library.cheat_versions(&text)?[0].id.clone();
    let text_edit = library.edit_text_version(&text, &text_parent, &[entry("money 99999")])?;

    let link = library.import_package(&game_launcher::packages::validate_link(
        "https://example.org/待下载",
    )?)?;
    let gone = package(
        &root.join("gone"),
        serde_json::json!({"schemaVersion":1,"name":"回收站中的表","type":"ct","files":["x.ct"],"entry":"x.ct"}),
        &[("x.ct", b"gone")],
    )?;
    let trashed = library.import_package(&validate_package(&gone, None)?)?;
    library.delete_cheat(&trashed)?;
    library.favorite_author("甲作者", "https://author.example")?;
    let favourite = library.favorite_authors()?[0].id.clone();
    library.update_favorite_author(&favourite, "https://site.example", 4, "常更新")?;
    library.favorite_author("无关作者", "")?;

    // Local trust for the default table on A.
    let copy = library.create_runtime_copy(&table, &table_v1)?;
    let fingerprint = library.review_copy(&copy)?.fingerprint;
    library.confirm_copy(&copy, &fingerprint)?;
    copy.discard()?;
    Ok(Source {
        library,
        game,
        other_game,
        table,
        table_v1,
        table_v2,
        trainer,
        text,
        text_edit,
        link,
        trashed,
    })
}

fn ids(library: &Library) -> Vec<String> {
    let mut ids: Vec<String> = library.cheat_resources().unwrap().into_iter().map(|r| r.id).collect();
    ids.sort();
    ids
}

fn sorted(mut ids: Vec<String>) -> Vec<String> {
    ids.sort();
    ids
}

fn game_named(library: &Library, title: &str) -> i64 {
    let games = library.browse(false, false).unwrap();
    let found: Vec<_> = games.iter().filter(|g| g.title == title).collect();
    assert_eq!(found.len(), 1, "{title}");
    found[0].id
}

fn original(library: &Library, resource: &str, version: &str, path: &str) -> Vec<u8> {
    let copy = library.create_runtime_copy(resource, version).unwrap();
    let bytes = fs::read(copy.directory().join(path)).unwrap();
    copy.discard().unwrap();
    bytes
}

#[test]
fn a_library_export_rebuilds_history_associations_and_defaults_offline_without_trust() -> Result<()>
{
    let dir = tempdir()?;
    let a = source(&dir)?;
    let out = dir.path().join("导出");
    let exported = a.library.export_cheats(&ExportScope::Library, &out)?;
    assert_eq!(exported.resources, 4, "the trashed resource stays behind");
    assert_eq!(exported.games, 2);
    assert_eq!(exported.authors, 2);
    let readme = fs::read_to_string(out.join("README.md"))?;
    for text in ["示例表", "示例修改器", "中文秘籍", "甲作者", "不含本机信任", "★ 共享默认"] {
        assert!(readme.contains(text), "{text}");
    }
    assert!(!readme.contains("回收站中的表"));
    assert!(out.join(INDEX).is_file());

    // Machine B: a clean library with no network or Drive.
    let mut b = Library::open(&dir.path().join("b"))?;
    let migrated = b.import_cheat_export(&out, true)?;
    assert_eq!(migrated.scope, "library");
    assert!(migrated.resources.iter().all(|r| r.status == "new"));
    assert_eq!(migrated.files, 4);
    assert_eq!(migrated.defaults, 1);
    assert_eq!(migrated.authors, 2);
    assert!(migrated.games.iter().all(|g| g.created && g.same_title.is_empty()));
    assert_eq!(
        ids(&b),
        sorted(vec![a.table.clone(), a.trainer.clone(), a.text.clone(), a.link.clone()])
    );
    assert!(!ids(&b).contains(&a.trashed));

    // History: same version IDs, order, parents, personal marks and edited notes.
    for resource in [&a.table, &a.trainer, &a.text, &a.link] {
        let theirs = serde_json::to_value(a.library.cheat_versions(resource)?)?;
        let ours = serde_json::to_value(b.cheat_versions(resource)?)?;
        assert_eq!(theirs, ours, "{resource}");
    }
    let table = b.cheat_versions(&a.table)?;
    assert_eq!(table[0].data.instructions, "先开游戏再激活");
    assert_eq!(table[0].data.features[0].zh, "无限生命值");
    assert_eq!(table[0].data.readme.as_deref(), Some("原始说明"));
    let text = b.cheat_versions(&a.text)?;
    assert_eq!(text[1].id, a.text_edit);
    assert!(text[1].data.personal);
    assert_eq!(text[1].data.parent_id.as_deref(), Some(text[0].id.as_str()));
    assert_eq!(text[1].data.text_entries[0].content, "money 99999");

    // Originals: bytes and fingerprints, including the Trainer's support file.
    assert_eq!(
        original(&b, &a.table, &a.table_v2, "示例.CT"),
        "<CheatTable>二</CheatTable>".as_bytes()
    );
    let trainer_version = b.cheat_versions(&a.trainer)?[0].id.clone();
    assert_eq!(original(&b, &a.trainer, &trainer_version, "data/设置.ini"), "语言=中文".as_bytes());
    assert_eq!(b.trainer_timing(&a.trainer)?, Timing::Delay { seconds: 5 });

    // Associations, author and the shared default; the local override stays on A.
    let game = game_named(&b, "示例游戏");
    let other = game_named(&b, "另一款游戏");
    let entry = |library: &Library, id: &str| {
        library.cheat_resources().unwrap().into_iter().find(|r| r.id == id).unwrap().entry_id
    };
    assert_eq!(entry(&b, &a.table), Some(b.shared_entry_id(game)?));
    assert_eq!(b.shared_entry_id(game)?, a.library.shared_entry_id(a.game)?);
    assert_eq!(b.shared_entry_id(other)?, a.library.shared_entry_id(a.other_game)?);
    assert_eq!(entry(&b, &a.text), Some(b.shared_entry_id(other)?));
    assert_eq!(entry(&b, &a.link), None);
    let defaults = b.cheat_defaults(game)?;
    assert_eq!(defaults.shared.as_deref(), Some(a.table_v1.as_str()));
    assert_eq!(defaults.local, None);
    let resource = b.cheat_resources()?.into_iter().find(|r| r.id == a.table).unwrap();
    assert_eq!(resource.metadata.author, "甲作者");
    assert_eq!(resource.metadata.tags, ["推荐"]);
    let authors = b.favorite_authors()?;
    assert_eq!(authors[0].name, "甲作者");
    assert_eq!((authors[0].rating, authors[0].notes.as_str()), (4, "常更新"));

    // Trust is local: the same bytes are not trusted on B.
    let copy = b.create_runtime_copy(&a.table, &a.table_v1)?;
    assert!(!b.review_copy(&copy)?.trusted);
    copy.discard()?;

    // Importing again changes nothing.
    let again = b.import_cheat_export(&out, true)?;
    assert!(again.resources.iter().all(|r| r.status == "duplicate" && r.added_versions == 0));
    assert_eq!((again.defaults, again.authors), (0, 0));
    assert_eq!(b.browse(false, false)?.len(), 2);
    Ok(())
}

#[test]
fn game_and_resource_exports_carry_only_their_scope() -> Result<()> {
    let dir = tempdir()?;
    let a = source(&dir)?;
    let by_game = dir.path().join("game");
    let exported = a.library.export_cheats(&ExportScope::Game { game: a.game }, &by_game)?;
    assert_eq!((exported.games, exported.resources, exported.versions), (1, 2, 3));
    assert_eq!(exported.authors, 1, "only favourites of exported resources");
    let mut b = Library::open(&dir.path().join("b"))?;
    let migrated = b.import_cheat_export(&by_game, true)?;
    assert_eq!(migrated.scope, "game");
    assert_eq!(ids(&b), sorted(vec![a.table.clone(), a.trainer.clone()]));
    let game = game_named(&b, "示例游戏");
    assert_eq!(b.cheat_defaults(game)?.shared.as_deref(), Some(a.table_v1.as_str()));
    assert_eq!(b.cheat_versions(&a.table)?.len(), 2, "the older release stays selectable");

    let one = dir.path().join("one");
    let exported = a.library.export_cheats(&ExportScope::Resource { resource: a.text.clone() }, &one)?;
    assert_eq!((exported.resources, exported.versions), (1, 2));
    let mut c = Library::open(&dir.path().join("c"))?;
    c.import_cheat_export(&one, true)?;
    assert_eq!(ids(&c), [a.text.clone()]);
    assert_eq!(game_named(&c, "另一款游戏"), c.browse(false, false)?[0].id);

    // Each version folder is also a standalone v1 package.
    let folder = fs::read_dir(&one)?
        .map(|e| e.unwrap().path())
        .find(|p| p.is_dir())
        .unwrap();
    let first = fs::read_dir(&folder)?.next().unwrap()?.path();
    let standalone = validate_package(&first.join("manifest.json"), None)?;
    assert_eq!(standalone.metadata().name, "中文秘籍");

    assert!(a.library.export_cheats(&ExportScope::Resource { resource: a.trashed.clone() },
        &dir.path().join("trashed")).is_err());
    assert!(!dir.path().join("trashed").exists());
    assert!(a.library.export_cheats(&ExportScope::Library, &one).is_err(), "never overwrites");
    Ok(())
}

#[test]
fn a_damaged_or_unsupported_export_leaves_the_library_unchanged() -> Result<()> {
    let dir = tempdir()?;
    let a = source(&dir)?;
    let out = dir.path().join("out");
    a.library.export_cheats(&ExportScope::Library, &out)?;
    let mut b = Library::open(&dir.path().join("b"))?;

    // A check reports the same and keeps nothing.
    let checked = b.import_cheat_export(&out, false)?;
    assert_eq!(checked.resources.len(), 4);
    assert!(ids(&b).is_empty());
    assert!(b.browse(false, false)?.is_empty());

    let trainer_file = walk(&out).into_iter().find(|p| p.ends_with("设置.ini")).unwrap();
    let good = fs::read(&trainer_file)?;
    fs::write(&trainer_file, "语言=英文")?;
    let error = b.import_cheat_export(&out, true).unwrap_err();
    assert!(format!("{error:#}").contains("示例修改器"), "{error:#}");
    assert!(ids(&b).is_empty());
    assert!(b.browse(false, false)?.is_empty());
    assert!(b.favorite_authors()?.is_empty());
    fs::write(&trainer_file, good)?;

    let index = out.join(INDEX);
    let original = fs::read_to_string(&index)?;
    fs::write(&index, original.replacen("\"schemaVersion\": 1", "\"schemaVersion\": 2", 1))?;
    let error = b.import_cheat_export(&out, true).unwrap_err();
    assert!(error.to_string().contains("不支持的清单版本"), "{error:#}");
    fs::write(&index, original)?;
    b.import_cheat_export(&out, true)?;
    assert_eq!(ids(&b).len(), 4);
    Ok(())
}

#[test]
fn existing_resources_merge_new_versions_and_deleted_ones_stay_deleted() -> Result<()> {
    let dir = tempdir()?;
    let mut a = source(&dir)?;
    let early = dir.path().join("early");
    a.library.export_cheats(&ExportScope::Library, &early)?;
    let mut b = Library::open(&dir.path().join("b"))?;
    b.import_cheat_export(&early, true)?;
    let game = game_named(&b, "示例游戏");
    // B keeps its own choice; B deletes the text cheat.
    b.set_cheat_default(game, Scope::Shared, Some(&a.table_v2))?;
    b.delete_cheat(&a.text)?;

    // A adds a third table release afterwards.
    let v3 = package(
        &dir.path().join("ct3"),
        serde_json::json!({"schemaVersion":1,"name":"示例表","type":"ct","resourceVersion":"3.0",
            "files":["示例.CT"],"entry":"示例.CT"}),
        &[("示例.CT", "<CheatTable>三</CheatTable>".as_bytes())],
    )?;
    let mut third = validate_package(&v3, None)?;
    third.retarget(Some(a.game), Some(a.table.clone()));
    a.library.import_cheat(&third)?;
    let later = dir.path().join("later");
    a.library.export_cheats(&ExportScope::Library, &later)?;

    let migrated = b.import_cheat_export(&later, true)?;
    let status = |id: &str| migrated.resources.iter().find(|r| r.id == id).unwrap().clone();
    assert_eq!((status(&a.table).status, status(&a.table).added_versions), ("merged", 1));
    assert_eq!(status(&a.text).status, "deleted");
    assert_eq!(status(&a.trainer).status, "duplicate");
    assert_eq!(b.cheat_versions(&a.table)?.len(), 3);
    assert!(!ids(&b).contains(&a.text));
    assert_eq!(b.cheat_defaults(game)?.shared.as_deref(), Some(a.table_v2.as_str()));
    assert_eq!(b.browse(false, false)?.len(), 2);
    Ok(())
}

#[test]
fn a_game_already_here_is_reused_and_a_same_titled_one_is_never_matched_by_name() -> Result<()> {
    let dir = tempdir()?;
    let a = source(&dir)?;
    let out = dir.path().join("out");
    a.library.export_cheats(&ExportScope::Game { game: a.game }, &out)?;
    let mut b = Library::open(&dir.path().join("b"))?;
    let local = add_game(&mut b, "示例游戏")?;
    let migrated = b.import_cheat_export(&out, true)?;
    assert_eq!(migrated.games.len(), 1);
    assert!(migrated.games[0].created);
    assert_eq!(migrated.games[0].same_title, [local]);
    assert!(b.cheat_defaults(local)?.shared.is_none());
    Ok(())
}

#[test]
fn an_imported_library_syncs_with_the_original_without_copies_or_conflicts() -> Result<()> {
    let dir = tempdir()?;
    let mut a = source(&dir)?;
    let drive = dir.path().join("drive").join("GameLauncher");
    fs::create_dir_all(&drive)?;
    a.library.sync_entries(&drive)?;
    a.library.sync_cheats(&drive)?;
    let out = dir.path().join("out");
    a.library.export_cheats(&ExportScope::Library, &out)?;
    let mut b = Library::open(&dir.path().join("b"))?;
    b.import_cheat_export(&out, true)?;
    for _ in 0..3 {
        b.sync_entries(&drive)?;
        let report = b.sync_cheats(&drive)?;
        assert!(report.warnings.is_empty(), "{:?}", report.warnings);
        a.library.sync_entries(&drive)?;
        a.library.sync_cheats(&drive)?;
    }
    assert!(b.cheat_conflicts()?.is_empty());
    assert!(a.library.cheat_conflicts()?.is_empty());
    assert_eq!(ids(&b), ids(&a.library));
    assert_eq!(b.browse(false, false)?.len(), 2);
    assert_eq!(a.library.browse(false, false)?.len(), 2);
    for resource in [&a.table, &a.trainer, &a.text] {
        assert_eq!(b.cheat_versions(resource)?.len(), a.library.cheat_versions(resource)?.len());
    }
    Ok(())
}

fn walk(from: &Path) -> Vec<PathBuf> {
    let mut found = vec![];
    let mut stack = vec![from.to_owned()];
    while let Some(dir) = stack.pop() {
        for entry in fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                stack.push(path);
            } else {
                found.push(path);
            }
        }
    }
    found
}

#[test]
fn a_later_export_fills_a_link_with_files_and_a_missing_default_on_a_resource_already_here()
-> Result<()> {
    let dir = tempdir()?;
    let mut a = source(&dir)?;
    let early = dir.path().join("early");
    a.library.export_cheats(&ExportScope::Library, &early)?;
    let mut b = Library::open(&dir.path().join("b"))?;
    b.import_cheat_export(&early, true)?;

    // On A afterwards: the saved link gets its table, and the text cheat becomes the default.
    let table = package(
        &dir.path().join("filled"),
        serde_json::json!({"schemaVersion":1,"name":"补上的表","type":"ct","author":"丙",
            "files":["补.CT"],"entry":"补.CT"}),
        &[("补.CT", "<CheatTable/>".as_bytes())],
    )?;
    let mut filled = validate_package(&table, None)?;
    filled.retarget(None, Some(a.link.clone()));
    a.library.import_cheat(&filled)?;
    a.library.set_cheat_default(a.other_game, Scope::Shared, Some(&a.text_edit))?;
    let later = dir.path().join("later");
    a.library.export_cheats(&ExportScope::Library, &later)?;

    let migrated = b.import_cheat_export(&later, true)?;
    let link = migrated.resources.iter().find(|r| r.id == a.link).unwrap();
    assert_eq!((link.status, link.added_versions), ("merged", 1));
    let resource = b.cheat_resources()?.into_iter().find(|r| r.id == a.link).unwrap();
    assert_eq!(resource.metadata.kind, game_launcher::catalog::Kind::Ct);
    assert_eq!(resource.metadata.author, "丙");
    assert_eq!(resource.metadata.source_url, "https://example.org/待下载");

    let other = game_named(&b, "另一款游戏");
    assert_eq!(b.cheat_defaults(other)?.shared.as_deref(), Some(a.text_edit.as_str()));
    assert_eq!(migrated.defaults, 1);
    assert_eq!(migrated.kept_defaults, 1, "the table's default was already here");
    Ok(())
}

#[test]
fn offline_migration_preserves_liked_flag_and_sync_revision() -> Result<()> {
    let dir = tempdir()?;
    let mut a = source(&dir)?;
    a.library.set_liked(a.game, true)?;
    let out = dir.path().join("out");
    a.library.export_cheats(&ExportScope::Library, &out)?;

    let index: serde_json::Value = serde_json::from_str(&fs::read_to_string(out.join(INDEX))?)?;
    let exported_games = index["games"].as_array().unwrap();
    let liked_entry = exported_games
        .iter()
        .find(|g| g["title"] == "示例游戏")
        .unwrap();
    let unliked_entry = exported_games
        .iter()
        .find(|g| g["title"] == "另一款游戏")
        .unwrap();
    assert_eq!(liked_entry["liked"], true);
    assert!(unliked_entry.get("liked").is_none());

    let mut b = Library::open(&dir.path().join("b"))?;
    b.import_cheat_export(&out, true)?;
    let overviews_b = b.browse_overview(false)?;
    assert!(
        overviews_b
            .iter()
            .find(|g| g.game.title == "示例游戏")
            .unwrap()
            .liked
    );
    assert!(
        !overviews_b
            .iter()
            .find(|g| g.game.title == "另一款游戏")
            .unwrap()
            .liked
    );

    // Syncing B -> shared -> clean C preserves `liked` on the exact same revision.
    let shared = dir.path().join("shared");
    fs::create_dir_all(&shared)?;
    b.sync_entries(&shared)?;
    let mut c = Library::open(&dir.path().join("c"))?;
    c.sync_entries(&shared)?;
    let overviews_c = c.browse_overview(false)?;
    assert!(
        overviews_c
            .iter()
            .find(|g| g.game.title == "示例游戏")
            .unwrap()
            .liked
    );
    assert!(
        !overviews_c
            .iter()
            .find(|g| g.game.title == "另一款游戏")
            .unwrap()
            .liked
    );
    Ok(())
}
