#![cfg(windows)]
//! Favourite authors are a search and ordering preference. They record a homepage, website,
//! rating and notes, count the resources they match, and travel to other devices. They never
//! grant trust, change compatibility or alter a default.

use anyhow::Result;
use game_launcher::{
    Installation, Library, agent,
    catalog::{Kind, Metadata},
    packages,
};
use std::fs;
use std::path::{Path, PathBuf};
use tempfile::{TempDir, tempdir};

fn linked(
    library: &mut Library,
    name: &str,
    author: &str,
    homepage: &str,
    game: Option<i64>,
) -> Result<String> {
    library.create_cheat(
        &Metadata {
            name: name.into(),
            kind: Kind::Link,
            author: author.into(),
            author_url: homepage.into(),
            source_url: "https://example.com/source".into(),
            ..Metadata::default()
        },
        game,
    )
}

fn game(library: &mut Library, title: &str) -> Result<i64> {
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

fn names(report: &agent::Report) -> Vec<String> {
    report
        .items
        .iter()
        .filter_map(|item| item["name"].as_str().map(str::to_owned))
        .collect()
}

#[test]
fn same_named_authors_with_different_pages_stay_apart_with_their_own_counts_and_order() -> Result<()>
{
    let dir = tempdir()?;
    let mut library = Library::open(dir.path())?;
    linked(&mut library, "表一", "同名", "https://one.example", None)?;
    linked(&mut library, "表二", "同名", "https://one.example", None)?;
    linked(&mut library, "表三", "同名", "https://two.example", None)?;

    let one = library.favorite_author("同名", "https://one.example")?;
    let two = library.favorite_author("同名", "https://two.example")?;
    assert_ne!(one, two, "同一作者名、不同主页必须是两条收藏");

    library.update_favorite_author(&one, "https://one-blog.example", 4, "一手资源")?;
    library.update_favorite_author(&two, "", 5, "更新快")?;
    let authors = library.favorite_authors()?;
    assert_eq!(authors.len(), 2);
    assert_eq!(authors[0].id, one);
    assert_eq!(authors[0].name, "同名");
    assert_eq!(authors[0].homepage, "https://one.example");
    assert_eq!(authors[0].website, "https://one-blog.example");
    assert_eq!(authors[0].rating, 4);
    assert_eq!(authors[0].notes, "一手资源");
    assert_eq!(authors[0].count, 2, "只计数同主页的资源");
    assert_eq!(authors[1].id, two);
    assert_eq!(authors[1].count, 1);

    // Adjustable priority: moving one ahead changes the order the library applies.
    library.move_favorite_author(&two, -1)?;
    let authors = library.favorite_authors()?;
    assert_eq!(
        authors.iter().map(|a| a.id.as_str()).collect::<Vec<_>>(),
        [two.as_str(), one.as_str()]
    );

    // Cancelling a favourite stops counting and sorting by it.
    library.remove_favorite_author(&two)?;
    let authors = library.favorite_authors()?;
    assert_eq!(authors.len(), 1);
    assert_eq!(authors[0].id, one);
    assert_eq!(authors[0].count, 2);
    Ok(())
}

#[test]
fn favourite_order_drives_list_and_prompt_text_and_removing_one_undoes_it() -> Result<()> {
    let dir = tempdir()?;
    let mut library = Library::open(dir.path())?;
    let game = game(&mut library, "示例游戏")?;
    linked(
        &mut library,
        "Rose 资源",
        "Rose",
        "https://rose.example",
        Some(game),
    )?;
    linked(
        &mut library,
        "李的资源",
        "李",
        "https://li.example",
        Some(game),
    )?;

    // 李 is added first, so it has the higher priority even though Rose's resource came first.
    let li = library.favorite_author("李", "https://li.example")?;
    let rose = library.favorite_author("Rose", "https://rose.example")?;
    library.update_favorite_author(&li, "", 5, "优先作者")?;
    assert_eq!(library.favorite_authors()?.len(), 2);

    assert_eq!(names(&agent::list(&library)?), ["李的资源", "Rose 资源"]);
    let (fields, report) = agent::draft(&library, &["find-game-cheats"], Some(game), &[])?;
    let text = report.items[0]["text"].as_str().unwrap();
    assert!(fields.preferences.contains("李"), "{}", fields.preferences);
    assert!(text.contains("李 · 主页 https://li.example · 1 份资源 · 评价 5/5 · 优先作者"));
    let li_at = text.find("李 · 主页").unwrap();
    let rose_at = text.find("Rose · 主页").unwrap();
    assert!(li_at < rose_at, "收藏顺序必须写进生成文本");

    library.remove_favorite_author(&rose)?;
    assert_eq!(names(&agent::list(&library)?), ["李的资源", "Rose 资源"]);
    let (fields, report) = agent::draft(&library, &["find-game-cheats"], Some(game), &[])?;
    assert!(fields.preferences.contains("李"));
    assert!(!fields.preferences.contains("Rose"));
    assert!(
        !report.items[0]["text"]
            .as_str()
            .unwrap()
            .contains("Rose · 主页")
    );
    Ok(())
}

#[test]
fn a_favourite_author_never_makes_a_new_resource_trusted_or_compatible() -> Result<()> {
    let dir = tempdir()?;
    let exe = dir.path().join("Game.exe");
    fs::write(&exe, b"build")?;
    let mut library = Library::open(dir.path())?;
    let game = library
        .add(
            "示例游戏".into(),
            Installation {
                executable: exe,
                args: vec![],
                working_directory: None,
                save_directory: None,
            },
            None,
        )?
        .id;
    let package = game_package(&dir, game, "Rose", "https://rose.example")?;
    let resource = library.import_package(&packages::validate_package(&package, None)?)?;
    let version = library.cheat_versions(&resource)?.remove(0).id;

    library.favorite_author("Rose", "https://rose.example")?;
    assert!(
        !library.inspect_originals(&resource, &version)?,
        "收藏作者不授信"
    );
    let build = library.game_build(game)?;
    assert_eq!(
        library.cheat_compatibility(game, &version, &build)?.state,
        game_launcher::compatibility::CompatibilityState::Unverified,
        "收藏作者不证明兼容"
    );
    Ok(())
}

fn game_package(dir: &TempDir, game: i64, author: &str, homepage: &str) -> Result<PathBuf> {
    let package = dir.path().join("package");
    fs::create_dir_all(&package)?;
    fs::write(package.join("Example.CT"), b"<CheatTable/>")?;
    fs::write(
        package.join("manifest.json"),
        serde_json::json!({
            "schemaVersion": 1,
            "gameId": game,
            "name": "示例表",
            "type": "ct",
            "author": author,
            "authorUrl": homepage,
            "files": ["Example.CT"],
            "entry": "Example.CT"
        })
        .to_string(),
    )?;
    Ok(package)
}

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
    fn sync(&mut self) -> Result<()> {
        self.library.sync_entries(&self.drive)?;
        self.library.sync_cheats(&self.drive)?;
        Ok(())
    }
}

fn files(from: &Path) -> Result<Vec<PathBuf>> {
    let mut found = vec![];
    let mut stack = vec![from.to_owned()];
    while let Some(dir) = stack.pop() {
        for entry in fs::read_dir(dir)? {
            let path = entry?.path();
            if path.is_dir() {
                stack.push(path);
            } else {
                found.push(path.strip_prefix(from)?.to_owned());
            }
        }
    }
    found.sort();
    Ok(found)
}

fn transport(from: &Device, to: &Device) -> Result<()> {
    for file in files(&from.drive)? {
        let target = to.drive.join(&file);
        fs::create_dir_all(target.parent().unwrap())?;
        fs::copy(from.drive.join(&file), target)?;
    }
    Ok(())
}

#[test]
fn another_device_reads_the_favourites_and_notes_and_removal_does_not_resurrect() -> Result<()> {
    let dir = tempdir()?;
    let (mut a, mut b) = (device(dir.path(), "a")?, device(dir.path(), "b")?);
    let author = a
        .library
        .favorite_author("Alice", "https://alice.example")?;
    a.library
        .update_favorite_author(&author, "https://alice.example/blog", 5, "英文优先")?;
    a.sync()?;
    transport(&a, &b)?;
    b.sync()?;

    let seen = b.library.favorite_authors()?;
    assert_eq!(seen.len(), 1);
    assert_eq!(seen[0].id, author);
    assert_eq!(seen[0].name, "Alice");
    assert_eq!(seen[0].homepage, "https://alice.example");
    assert_eq!(seen[0].website, "https://alice.example/blog");
    assert_eq!(seen[0].rating, 5);
    assert_eq!(seen[0].notes, "英文优先");

    a.library.remove_favorite_author(&author)?;
    a.sync()?;
    transport(&a, &b)?;
    b.sync()?;
    assert!(b.library.favorite_authors()?.is_empty(), "取消收藏也要同步");

    // A device that still has the pre-deletion record cannot bring it back.
    b.library.sync_entries(&b.drive)?;
    b.library.sync_cheats(&b.drive)?;
    assert!(b.library.favorite_authors()?.is_empty());
    Ok(())
}

#[test]
fn a_note_edited_on_the_other_device_converges_back() -> Result<()> {
    let dir = tempdir()?;
    let (mut a, mut b) = (device(dir.path(), "a")?, device(dir.path(), "b")?);
    let author = a
        .library
        .favorite_author("Alice", "https://alice.example")?;
    a.sync()?;
    transport(&a, &b)?;
    b.sync()?;
    b.library
        .update_favorite_author(&author, "", 3, "B 端备注")?;
    b.sync()?;
    transport(&b, &a)?;
    a.sync()?;
    transport(&a, &b)?;
    b.sync()?;

    for device in [&a, &b] {
        let authors = device.library.favorite_authors()?;
        assert_eq!(authors.len(), 1, "{:?}", authors);
        assert_eq!(authors[0].id, author);
        assert_eq!(authors[0].rating, 3);
        assert_eq!(authors[0].notes, "B 端备注");
    }
    Ok(())
}

#[test]
fn the_same_author_added_twice_is_one_favourite_with_the_latest_notes() -> Result<()> {
    let dir = tempdir()?;
    let mut library = Library::open(dir.path())?;
    let first = library.favorite_author("Alice", "https://alice.example")?;
    library.update_favorite_author(&first, "", 2, "旧备注")?;
    let second = library.favorite_author("alice ", " https://alice.example ")?;
    assert_eq!(first, second, "大小写和空白的差异不算另一位作者");
    assert_eq!(library.favorite_authors()?.len(), 1);
    assert_eq!(library.favorite_authors()?[0].notes, "旧备注");
    let third = library.favorite_author("Alice", "https://elsewhere.example")?;
    assert_ne!(first, third);
    assert_eq!(library.favorite_authors()?.len(), 2);
    Ok(())
}

#[test]
fn concurrent_notes_settle_on_the_same_value_on_both_devices() -> Result<()> {
    let dir = tempdir()?;
    let (mut a, mut b) = (device(dir.path(), "a")?, device(dir.path(), "b")?);
    let author = a
        .library
        .favorite_author("Alice", "https://alice.example")?;
    a.sync()?;
    transport(&a, &b)?;
    b.sync()?;
    a.library
        .update_favorite_author(&author, "", 4, "A 端备注")?;
    b.library
        .update_favorite_author(&author, "", 2, "B 端备注")?;
    for _ in 0..3 {
        a.sync()?;
        transport(&a, &b)?;
        b.sync()?;
        transport(&b, &a)?;
    }
    let on_a = &a.library.favorite_authors()?[0];
    let on_b = &b.library.favorite_authors()?[0];
    assert_eq!(on_a.notes, on_b.notes);
    assert_eq!(on_a.rating, on_b.rating);
    assert!(a.library.cheat_conflicts()?.is_empty());
    assert!(b.library.cheat_conflicts()?.is_empty());
    Ok(())
}

#[test]
fn a_library_that_predates_favourites_migrates_on_open() -> Result<()> {
    let dir = tempdir()?;
    let path = dir.path().join("db");
    drop(Library::open(&path)?);
    // The state ticket 16 left behind: version 16 and no authors table yet.
    let connection = rusqlite::Connection::open(path.join("library.sqlite3"))?;
    connection.execute_batch(
        "DROP TABLE cheat_authors; DROP TABLE cheat_trash_settings; DROP TABLE cheat_sync_freed;
         ALTER TABLE cheat_resources DROP COLUMN deleted_unix_ms;
         ALTER TABLE cheat_resources DROP COLUMN purged;
         PRAGMA user_version = 16;",
    )?;
    drop(connection);

    let mut library = Library::open(&path)?;
    assert!(library.favorite_authors()?.is_empty());
    let id = library.favorite_author("Alice", "https://alice.example")?;
    assert_eq!(library.favorite_authors()?[0].id, id);
    Ok(())
}

#[test]
fn favourites_that_tied_on_a_position_can_still_be_reordered() -> Result<()> {
    let dir = tempdir()?;
    let (mut a, mut b) = (device(dir.path(), "a")?, device(dir.path(), "b")?);
    // Each device adds its first favourite before syncing, so both records start at position 0.
    a.library.favorite_author("Rose", "https://rose.example")?;
    b.library.favorite_author("李", "https://li.example")?;
    a.sync()?;
    transport(&a, &b)?;
    b.sync()?;
    transport(&b, &a)?;
    a.sync()?;

    let before: Vec<String> = a
        .library
        .favorite_authors()?
        .iter()
        .map(|author| author.id.clone())
        .collect();
    assert_eq!(before.len(), 2);
    let positions: Vec<i64> = a
        .library
        .favorite_authors()?
        .iter()
        .map(|author| author.position)
        .collect();
    assert_eq!(positions[0], positions[1], "the fixture must tie the two positions");

    a.library.move_favorite_author(&before[0], 1)?;
    let authors = a.library.favorite_authors()?;
    assert_eq!(
        authors.iter().map(|author| author.id.as_str()).collect::<Vec<_>>(),
        [before[1].as_str(), before[0].as_str()],
        "a tied position must still reorder"
    );
    let mut positions: Vec<i64> = authors.iter().map(|author| author.position).collect();
    positions.sort_unstable();
    positions.dedup();
    assert_eq!(positions.len(), 2, "the move must leave distinct positions");
    Ok(())
}
