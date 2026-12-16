#![cfg(windows)]
//! What the launcher makes of the package an Agent left in its run directory.
use game_launcher::{Library, agent};
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};

fn write(path: &Path, contents: &str) -> PathBuf {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, contents).unwrap();
    path.to_owned()
}

fn link(name: &str) -> String {
    json!({
        "schemaVersion": 1,
        "game": {"name": "Example Game"},
        "name": name,
        "type": "link",
        "files": [],
        "sourceUrl": "https://example.com/table",
    })
    .to_string()
}

fn report(value: &agent::Report) -> Value {
    serde_json::to_value(value).unwrap()
}

#[test]
fn a_package_one_level_down_is_validated_like_cheats_validate_and_nothing_is_imported() {
    let data = tempfile::tempdir().unwrap();
    let run = tempfile::tempdir().unwrap();
    let manifest = write(
        &run.path().join(r"pkg\manifest.json"),
        &link("Example Link"),
    );
    let mut library = Library::open(data.path()).unwrap();

    let (located, found) = agent::validate_run(&mut library, run.path()).unwrap();
    let direct = agent::import(&mut library, std::slice::from_ref(&manifest), false).unwrap();
    // The summary needs the path without digging it back out of the report.
    assert_eq!(located, Some(manifest));
    assert_eq!(report(&found), report(&direct));
    assert_eq!(found.errors.len(), 0, "{}", report(&found));
    assert_eq!(found.items[0]["status"], "new");
    assert!(library.cheat_resources().unwrap().is_empty());
}

#[test]
fn an_invalid_package_reports_each_problem_as_validate_does() {
    let data = tempfile::tempdir().unwrap();
    let run = tempfile::tempdir().unwrap();
    let mut bad: Value = serde_json::from_str(&link("Bad")).unwrap();
    bad["trusted"] = json!(true);
    let manifest = write(&run.path().join("manifest.json"), &bad.to_string());
    let mut library = Library::open(data.path()).unwrap();

    let (_, found) = agent::validate_run(&mut library, run.path()).unwrap();
    let found = report(&found);
    let direct =
        report(&agent::import(&mut library, std::slice::from_ref(&manifest), false).unwrap());
    assert_eq!(found, direct);
    let errors = found["errors"].as_array().unwrap();
    assert_eq!(errors.len(), 1, "{found}");
    assert_eq!(errors[0]["code"], "invalid_manifest");
    assert!(
        errors[0]["message"].as_str().unwrap().contains("trusted"),
        "{found}"
    );
}

#[test]
fn no_package_says_where_it_was_expected_and_what_was_there() {
    let data = tempfile::tempdir().unwrap();
    let run = tempfile::tempdir().unwrap();
    write(&run.path().join("prompt.md"), "提示词");
    write(&run.path().join(r"out\table.json"), "{}");
    write(&run.path().join(r"a\b\c\manifest.json"), &link("Too deep"));
    let mut library = Library::open(data.path()).unwrap();

    let (_, found) = agent::validate_run(&mut library, run.path()).unwrap();
    let found = report(&found);
    assert_eq!(found["items"], json!([]));
    let errors = found["errors"].as_array().unwrap();
    assert_eq!(errors.len(), 1, "{found}");
    assert_eq!(errors[0]["code"], "no_manifest");
    let expected = run.path().join("manifest.json");
    assert_eq!(errors[0]["item"], json!(expected.display().to_string()));
    let message = errors[0]["message"].as_str().unwrap();
    assert!(
        message.contains(&expected.display().to_string()),
        "{message}"
    );
    assert!(message.contains(r"out\table.json"), "{message}");
    assert!(!message.contains("prompt.md"), "{message}");
}

#[test]
fn several_packages_are_ambiguous_and_every_candidate_is_listed() {
    let data = tempfile::tempdir().unwrap();
    let run = tempfile::tempdir().unwrap();
    let first = write(&run.path().join(r"a\manifest.json"), &link("A"));
    let second = write(&run.path().join(r"b\c\manifest.json"), &link("B"));
    let mut library = Library::open(data.path()).unwrap();

    let (_, found) = agent::validate_run(&mut library, run.path()).unwrap();
    let found = report(&found);
    assert_eq!(found["items"], json!([]));
    let errors = found["errors"].as_array().unwrap();
    assert_eq!(errors.len(), 1, "{found}");
    assert_eq!(errors[0]["code"], "ambiguous_manifest");
    // One shape for `item` everywhere: the path the command was about, not a list.
    assert_eq!(
        errors[0]["item"],
        json!(run.path().join("manifest.json").display().to_string())
    );
    let message = errors[0]["message"].as_str().unwrap();
    for path in [&first, &second, &run.path().join("manifest.json")] {
        assert!(message.contains(&path.display().to_string()), "{message}");
    }
}

#[test]
fn a_run_directory_that_cannot_be_read_is_not_reported_as_an_empty_one() {
    let data = tempfile::tempdir().unwrap();
    let run = tempfile::tempdir().unwrap();
    let gone = run.path().join("20261216-143000-12");
    let mut library = Library::open(data.path()).unwrap();

    let (_, found) = agent::validate_run(&mut library, &gone).unwrap();
    let found = report(&found);
    let errors = found["errors"].as_array().unwrap();
    assert_eq!(errors[0]["code"], "unreadable_run_dir", "{found}");
    assert_eq!(
        errors[0]["item"],
        json!(gone.join("manifest.json").display().to_string())
    );
}
