#![cfg(windows)]
use anyhow::Result;
use game_launcher::{
    Library,
    packages::validate_package,
    tools::{CeState, Clues, Timing, system_clues},
};
use std::{fs, path::Path};
use tempfile::tempdir;

const SYSTEM_EXE: &str = r"C:\Windows\System32\hostname.exe";

/// An inert stand-in for a CE install. The entry is a real system EXE so that it
/// carries a version resource; the engine is plain bytes without one.
fn fake_install(dir: &Path) -> Result<()> {
    fs::create_dir_all(dir)?;
    fs::copy(SYSTEM_EXE, dir.join("Cheat Engine.exe"))?;
    fs::write(dir.join("cheatengine-x86_64.exe"), "inert")?;
    fs::write(dir.join("cheatengine-i386.exe"), "inert")?;
    Ok(())
}

#[test]
fn nothing_found_reports_not_found_without_an_engine() -> Result<()> {
    let dir = tempdir()?;
    let db = Library::open(&dir.path().join("db"))?;
    let missing = dir.path().join("gone");
    let clues = Clues {
        install_dirs: vec![missing.clone()],
        association: Some(format!("\"{}\" \"%1\"", missing.join("Cheat Engine.exe").display())),
    };
    let ce = db.cheat_engine(&clues)?;
    assert_eq!(ce.state, CeState::NotFound);
    assert!(ce.engine.is_none());
    Ok(())
}

#[test]
fn discovery_prefers_the_x64_engine_and_reports_entry_and_engine_versions_separately()
-> Result<()> {
    let dir = tempdir()?;
    let db = Library::open(&dir.path().join("db"))?;
    let install = dir.path().join("Cheat Engine 测试 7.7");
    fake_install(&install)?;
    let ce = db.cheat_engine(&Clues {
        install_dirs: vec![dir.path().join("gone"), install.clone()],
        association: None,
    })?;
    assert_eq!(ce.state, CeState::Detected);
    assert_eq!(ce.engine, Some(install.join("cheatengine-x86_64.exe")));
    assert_eq!(ce.entry, Some(install.join("Cheat Engine.exe")));
    assert!(ce.entry_version.as_deref().is_some_and(|v| v.starts_with("10.")));
    assert_eq!(ce.engine_version, None, "unknown engine versions stay unknown");
    Ok(())
}

#[test]
fn the_association_command_is_only_a_path_clue() -> Result<()> {
    let dir = tempdir()?;
    let db = Library::open(&dir.path().join("db"))?;
    let install = dir.path().join("C E 关联");
    fake_install(&install)?;
    let command = format!("\"{}\" \"%1\"", install.join("Cheat Engine.exe").display());
    let ce = db.cheat_engine(&Clues {
        install_dirs: vec![],
        association: Some(command),
    })?;
    assert_eq!(ce.state, CeState::Detected);
    assert_eq!(ce.engine, Some(install.join("cheatengine-x86_64.exe")));
    Ok(())
}

#[test]
fn each_device_keeps_its_own_choice_and_a_stale_choice_needs_repair() -> Result<()> {
    let dir = tempdir()?;
    let detected = dir.path().join("detected");
    fake_install(&detected)?;
    let clues = Clues {
        install_dirs: vec![detected.clone()],
        association: None,
    };
    let a = Library::open(&dir.path().join("a"))?;
    let b = Library::open(&dir.path().join("b"))?;
    let manual = dir.path().join("便携 CE");
    fake_install(&manual)?;
    let engine = manual.join("cheatengine-i386.exe");
    a.choose_cheat_engine(Some(&engine))?;
    assert!(a.choose_cheat_engine(Some(&manual.join("none.exe"))).is_err());
    assert!(a.choose_cheat_engine(Some(&manual)).is_err(), "a folder is not an EXE");

    let chosen = a.cheat_engine(&clues)?;
    assert_eq!((chosen.state, chosen.engine), (CeState::Chosen, Some(engine.clone())));
    assert_eq!(b.cheat_engine(&clues)?.engine, Some(detected.join("cheatengine-x86_64.exe")));
    drop(a);
    let a = Library::open(&dir.path().join("a"))?;
    assert_eq!(a.cheat_engine(&clues)?.configured, Some(engine.clone()));

    fs::remove_dir_all(&manual)?;
    let stale = a.cheat_engine(&clues)?;
    assert_eq!(stale.state, CeState::Stale);
    assert_eq!(stale.engine, None, "a stale choice never falls back silently");
    a.choose_cheat_engine(None)?;
    assert_eq!(a.cheat_engine(&clues)?.state, CeState::Detected);
    Ok(())
}

#[test]
fn choosing_the_launcher_entry_resolves_to_the_engine_beside_it() -> Result<()> {
    let dir = tempdir()?;
    let db = Library::open(&dir.path().join("db"))?;
    let install = dir.path().join("CE");
    fake_install(&install)?;
    db.choose_cheat_engine(Some(&install.join("Cheat Engine.exe")))?;
    let ce = db.cheat_engine(&Clues::default())?;
    assert_eq!(ce.engine, Some(install.join("cheatengine-x86_64.exe")));
    Ok(())
}

#[test]
fn detecting_ce_grants_no_trust() -> Result<()> {
    let dir = tempdir()?;
    let mut db = Library::open(&dir.path().join("db"))?;
    let table = dir.path().join("a.ct");
    fs::write(&table, "<CheatTable/>")?;
    let id = db.import_package(&validate_package(&table, None)?)?;
    let version = db.cheat_versions(&id)?.remove(0).id;
    let _ = db.cheat_engine(&system_clues())?;
    assert!(!db.inspect_originals(&id, &version)?);
    Ok(())
}

#[test]
fn system_clues_are_absolute_paths() {
    let clues = system_clues();
    println!("{clues:?}");
    assert!(clues.install_dirs.iter().all(|d| d.is_absolute()));
}

fn trainer(db: &mut Library, root: &Path) -> Result<(String, String)> {
    let dir = root.join("Trainer 测试");
    fs::create_dir_all(&dir)?;
    fs::copy(SYSTEM_EXE, dir.join("trainer.exe"))?;
    fs::write(dir.join("data.ini"), "a=1")?;
    let id = db.import_package(&validate_package(&dir, Some("trainer.exe"))?)?;
    let version = db.cheat_versions(&id)?.remove(0).id;
    Ok((id, version))
}

#[test]
fn trainers_open_after_the_game_by_default_and_keep_a_valid_choice() -> Result<()> {
    let dir = tempdir()?;
    let mut db = Library::open(&dir.path().join("db"))?;
    let (id, _) = trainer(&mut db, dir.path())?;
    assert_eq!(db.trainer_timing(&id)?, Timing::AfterGame);
    for bad in [0, 601] {
        assert!(db.set_trainer_timing(&id, Timing::Delay { seconds: bad }).is_err());
    }
    db.set_trainer_timing(&id, Timing::Delay { seconds: 15 })?;
    drop(db);
    let mut db = Library::open(&dir.path().join("db"))?;
    assert_eq!(db.trainer_timing(&id)?, Timing::Delay { seconds: 15 });
    db.set_trainer_timing(&id, Timing::Manual)?;
    db.set_trainer_timing(&id, Timing::BeforeGame)?;
    assert_eq!(db.trainer_timing(&id)?, Timing::BeforeGame);

    let table = dir.path().join("a.ct");
    fs::write(&table, "<CheatTable/>")?;
    let ct = db.import_package(&validate_package(&table, None)?)?;
    assert!(db.set_trainer_timing(&ct, Timing::Manual).is_err());
    Ok(())
}

fn trust(db: &Library, id: &str, version: &str) -> Result<String> {
    let copy = db.create_runtime_copy(id, version)?;
    let fingerprint = db.review_copy(&copy)?.fingerprint;
    db.confirm_copy(&copy, &fingerprint)?;
    Ok(fingerprint)
}

fn refusal(result: Result<impl Sized>) -> String {
    match result {
        Ok(_) => panic!("expected the tool to be refused"),
        Err(error) => format!("{error:#}"),
    }
}

#[test]
fn a_trusted_trainer_opens_from_its_copy_until_trust_is_revoked() -> Result<()> {
    let dir = tempdir()?;
    let mut db = Library::open(&dir.path().join("db"))?;
    let (id, version) = trainer(&mut db, dir.path())?;
    let clues = Clues::default();
    assert!(refusal(db.prepare_tool(&id, &version, &clues)).contains("尚未在本机确认"));
    let fingerprint = trust(&db, &id, &version)?;
    db.set_trainer_timing(&id, Timing::Delay { seconds: 3 })?;

    let launch = db.prepare_tool(&id, &version, &clues)?;
    assert_eq!(launch.timing, Timing::Delay { seconds: 3 });
    assert_eq!(launch.program, launch.directory().join("trainer.exe"));
    assert!(launch.args.is_empty());
    let copy = launch.directory().to_owned();
    let tool = db.start_tool(launch)?;
    assert!(tool.process.pid > 0);
    assert_eq!(tool.process.wait(std::time::Duration::from_secs(20))?, Some(0));
    assert!(copy.exists(), "the copy lives as long as the started tool");
    drop(tool);
    assert!(!copy.exists());

    db.revoke_trust(&fingerprint)?;
    assert!(refusal(db.prepare_tool(&id, &version, &clues)).contains("尚未在本机确认"));
    Ok(())
}

#[test]
fn replaced_dependencies_block_the_run_before_and_after_preparing() -> Result<()> {
    let dir = tempdir()?;
    let mut db = Library::open(&dir.path().join("db"))?;
    let (id, version) = trainer(&mut db, dir.path())?;
    trust(&db, &id, &version)?;

    let launch = db.prepare_tool(&id, &version, &Clues::default())?;
    fs::write(launch.directory().join("data.ini"), "a=2")?;
    assert!(refusal(db.start_tool(launch)).contains("尚未在本机确认"));

    let mut data = db.cheat_versions(&id)?.remove(0).data;
    let replacement = dir.path().join("replacement");
    fs::create_dir(&replacement)?;
    fs::copy(SYSTEM_EXE, replacement.join("trainer.exe"))?;
    fs::write(replacement.join("data.ini"), "a=3")?;
    let other = db.import_package(&validate_package(&replacement, Some("trainer.exe"))?)?;
    data.files = db.cheat_versions(&other)?.remove(0).data.files;
    let replaced = db.append_cheat_version(&id, game_launcher::catalog::Kind::Trainer, &data)?;
    assert!(refusal(db.prepare_tool(&id, &replaced, &Clues::default())).contains("尚未在本机确认"));
    Ok(())
}

#[test]
fn tables_need_ce_and_are_passed_as_one_argument_without_other_switches() -> Result<()> {
    let dir = tempdir()?;
    let mut db = Library::open(&dir.path().join("db"))?;
    let table = dir.path().join("测试 A.ct");
    fs::write(&table, "<CheatTable/>")?;
    let id = db.import_package(&validate_package(&table, None)?)?;
    let version = db.cheat_versions(&id)?.remove(0).id;
    trust(&db, &id, &version)?;
    assert!(refusal(db.prepare_tool(&id, &version, &Clues::default())).contains("未找到 Cheat Engine"));

    let install = dir.path().join("Cheat Engine 中文");
    fake_install(&install)?;
    let clues = Clues {
        install_dirs: vec![install.clone()],
        association: None,
    };
    let launch = db.prepare_tool(&id, &version, &clues)?;
    assert_eq!(launch.program, install.join("cheatengine-x86_64.exe"));
    assert_eq!(launch.working_directory, install);
    assert_eq!(launch.args, [launch.directory().join("测试 A.ct").into_os_string()]);
    assert_eq!(launch.timing, Timing::AfterGame);

    let gone = dir.path().join("gone.exe");
    fs::copy(SYSTEM_EXE, &gone)?;
    db.choose_cheat_engine(Some(&gone))?;
    fs::remove_file(&gone)?;
    assert!(refusal(db.prepare_tool(&id, &version, &clues)).contains("路径已失效"));
    Ok(())
}

#[test]
fn text_and_links_never_run() -> Result<()> {
    let dir = tempdir()?;
    let mut db = Library::open(&dir.path().join("db"))?;
    let text = dir.path().join("秘籍.txt");
    fs::write(&text, "give gold")?;
    let id = db.import_package(&validate_package(&text, None)?)?;
    let version = db.cheat_versions(&id)?.remove(0).id;
    assert!(refusal(db.prepare_tool(&id, &version, &Clues::default())).contains("只显示和复制"));
    Ok(())
}
