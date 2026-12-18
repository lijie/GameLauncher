#![cfg(windows)]
//! The complete save version kept after handoff and before any process starts for a
//! cheat launch, and the cases where it cannot be kept.
//! Uses an isolated data folder, a temporary Drive root, harmless samples and a fake
//! tool. It never reads or writes a personal save.
use game_launcher::{Library, packages::validate_package, tools::Timing};
use serde_json::Value;
use std::collections::BTreeSet;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::time::{Duration, Instant};
use std::{fs, thread};
use tempfile::TempDir;
use zip::ZipArchive;

const CLI: &str = env!("CARGO_BIN_EXE_game-launcher");
const FAKE_TOOL: &str = env!("CARGO_BIN_EXE_game-launcher-fake-tool");

struct Fixture {
    data: TempDir,
    _drive: TempDir,
    saves: PathBuf,
    game: String,
}

impl Fixture {
    /// A game that exits at once, with `progress.txt` in its local save folder and a
    /// Drive root configured for this computer.
    fn new(progress: Option<&str>) -> Self {
        Self::build(progress, true)
    }

    /// The same, on a computer without a Drive root.
    fn without_drive(progress: Option<&str>) -> Self {
        Self::build(progress, false)
    }

    fn build(progress: Option<&str>, with_drive: bool) -> Self {
        let data = TempDir::new().unwrap();
        let drive = TempDir::new().unwrap();
        let saves = data.path().join("本机存档");
        if let Some(progress) = progress {
            fs::create_dir_all(&saves).unwrap();
            fs::write(saves.join("progress.txt"), progress).unwrap();
        }
        fs::create_dir_all(data.path().join("tool log")).unwrap();
        if with_drive {
            json(cli(
                data.path(),
                &["drive", "configure", drive.path().to_str().unwrap()],
                "exit",
            ));
        }
        let mut fixture = Self {
            data,
            _drive: drive,
            saves,
            game: String::new(),
        };
        fixture.game = fixture.add(&Self::cmd(), &["/d", "/c", "exit 0"], progress.is_some());
        fixture
    }

    fn cmd() -> PathBuf {
        PathBuf::from(std::env::var_os("SystemRoot").unwrap()).join("System32/cmd.exe")
    }

    fn powershell() -> PathBuf {
        PathBuf::from(std::env::var_os("SystemRoot").unwrap())
            .join("System32/WindowsPowerShell/v1.0/powershell.exe")
    }

    fn add(&self, exe: &Path, args: &[&str], with_saves: bool) -> String {
        let mut command = vec![
            "add".to_owned(),
            "恢复点测试游戏".to_owned(),
            exe.to_str().unwrap().to_owned(),
            "--cwd".to_owned(),
            self.data.path().to_str().unwrap().to_owned(),
        ];
        if with_saves {
            command.extend(["--save-dir".to_owned(), self.saves.to_str().unwrap().to_owned()]);
        }
        command.extend(args.iter().map(|arg| format!("--arg={arg}")));
        let args: Vec<&str> = command.iter().map(String::as_str).collect();
        json(self.run(&args, "exit"))["id"].as_i64().unwrap().to_string()
    }

    fn run(&self, args: &[&str], mode: &str) -> Output {
        cli(self.data.path(), args, mode)
    }

    fn library(&self) -> Library {
        Library::open(self.data.path()).unwrap()
    }

    /// A trusted trainer whose entry is the fake tool.
    fn trainer(&self, timing: Timing) -> (String, String) {
        let source = self.data.path().join("Trainer 源");
        fs::create_dir_all(&source).unwrap();
        fs::copy(FAKE_TOOL, source.join("trainer.exe")).unwrap();
        fs::write(source.join("data.ini"), "a=1").unwrap();
        let mut db = self.library();
        let id = db
            .import_package(&validate_package(&source, Some("trainer.exe")).unwrap())
            .unwrap();
        let version = db.cheat_versions(&id).unwrap().remove(0).id;
        let copy = db.create_runtime_copy(&id, &version).unwrap();
        let fingerprint = db.review_copy(&copy).unwrap().fingerprint;
        db.confirm_copy(&copy, &fingerprint).unwrap();
        db.set_trainer_timing(&id, timing).unwrap();
        (id, version)
    }

    /// The local save versions this computer keeps.
    fn versions_folder(&self) -> PathBuf {
        self.data.path().join("save-versions").join(&self.game)
    }

    fn snapshot(&self) -> String {
        let version = json(self.run(&["saves", "snapshot", &self.game], "exit"));
        version["id"].as_str().unwrap().to_owned()
    }

    fn launch(&self, tool: &(String, String), mode: &str) -> Output {
        self.run(
            &[
                "launch",
                &self.game,
                "--tool",
                &tool.0,
                "--tool-version",
                &tool.1,
            ],
            mode,
        )
    }

    fn finish_game(&self) -> Value {
        fs::write(self.data.path().join("finish.txt"), []).unwrap();
        wait_for("the play session to end", || {
            let sessions = json(self.run(&["sessions", &self.game], "exit"));
            sessions[0]["ended_unix_ms"].is_u64().then_some(sessions)
        })
    }

    /// PIDs of fake tools that logged `event`.
    fn events(&self, event: &str) -> Vec<u32> {
        let prefix = format!("{event}-");
        fs::read_dir(self.data.path().join("tool log"))
            .unwrap()
            .filter_map(|entry| entry.unwrap().file_name().into_string().ok())
            .filter_map(|name| name.strip_prefix(&prefix)?.parse().ok())
            .collect()
    }
}

fn cli(data: &Path, args: &[&str], mode: &str) -> Output {
    Command::new(CLI)
        .env("GAME_LAUNCHER_DATA_DIR", data)
        .env("FAKE_TOOL_LOG", data.join("tool log"))
        .env("FAKE_TOOL_MODE", mode)
        .args(args)
        .output()
        .unwrap()
}

fn json(output: Output) -> Value {
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    serde_json::from_slice(&output.stdout).unwrap()
}

fn failure(output: Output) -> String {
    assert!(
        !output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stdout)
    );
    String::from_utf8_lossy(&output.stderr).into_owned()
}

fn wait_for<T>(what: &str, mut check: impl FnMut() -> Option<T>) -> T {
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        if let Some(value) = check() {
            return value;
        }
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        thread::sleep(Duration::from_millis(100));
    }
}

/// Stored version IDs, ignoring the pending-write markers beside them.
fn versions(folder: &Path) -> Vec<String> {
    let mut ids: Vec<_> = fs::read_dir(folder)
        .map(|entries| {
            entries
                .filter_map(|entry| entry.ok()?.file_name().into_string().ok())
                .filter_map(|name| name.strip_suffix(".zip").map(str::to_owned))
                .collect()
        })
        .unwrap_or_default();
    ids.sort();
    ids
}

fn read_zip(file: &Path, name: &str) -> Vec<u8> {
    let mut archive = ZipArchive::new(std::io::BufReader::new(fs::File::open(file).unwrap())).unwrap();
    let mut entry = archive.by_name(name).unwrap();
    let mut bytes = Vec::new();
    entry.read_to_end(&mut bytes).unwrap();
    bytes
}

fn progress(folder: &Path, id: &str) -> String {
    String::from_utf8(read_zip(&folder.join(format!("{id}.zip")), "progress.txt")).unwrap()
}

/// The source versions this version was captured from.
fn parents(folder: &Path, id: &str) -> Vec<String> {
    let archive =
        ZipArchive::new(std::io::BufReader::new(fs::File::open(folder.join(format!("{id}.zip"))).unwrap()))
            .unwrap();
    let lineage: Value = serde_json::from_slice(archive.comment()).unwrap();
    lineage["parents"]
        .as_array()
        .unwrap()
        .iter()
        .map(|parent| parent.as_str().unwrap().to_owned())
        .collect()
}

fn heads(folder: &Path) -> Vec<String> {
    let all = versions(folder);
    let sources: BTreeSet<_> = all.iter().flat_map(|id| parents(folder, id)).collect();
    all.into_iter().filter(|id| !sources.contains(id)).collect()
}

#[test]
fn the_restore_point_keeps_the_selected_progress_without_a_new_branch() {
    let fixture = Fixture::new(Some("one"));
    let first = fixture.snapshot();
    fs::write(fixture.saves.join("progress.txt"), "two").unwrap();
    let second = fixture.snapshot();
    let trainer = fixture.trainer(Timing::Manual);

    // Two different progresses exist; the player picks the first one for this launch.
    let receipt = json(fixture.run(
        &[
            "launch",
            &fixture.game,
            "--share-version",
            &first,
            "--tool",
            &trainer.0,
            "--tool-version",
            &trainer.1,
        ],
        "exit",
    ));
    let point = &receipt["restore_point"];
    assert_eq!(point["status"], "created", "{receipt}");
    assert_eq!(point["shared"], true, "{receipt}");
    let restore = point["version"]["id"].as_str().unwrap().to_owned();
    let folder = fixture.versions_folder();

    // The restore point holds what the player selected, not the other progress.
    assert_eq!(progress(&folder, &restore), "one");
    assert_eq!(parents(&folder, &restore).len(), 1);
    let published = parents(&folder, &restore).remove(0);
    assert_eq!(progress(&folder, &published), "one", "the published continuation holds the selection");
    assert_eq!(parents(&folder, &published), [second.clone()]);

    // The version saved when the game exits descends from the restore point.
    let played = wait_for("the saved play version", || {
        let folder = &folder;
        versions(folder)
            .into_iter()
            .find(|id| parents(folder, id) == [restore.clone()])
    });
    assert_eq!(
        heads(&folder),
        [played.clone()],
        "the restore point adds no extra progress branch"
    );

    // A normal launch continues the line instead of asking the player to choose again.
    json(fixture.run(&["launch", &fixture.game], "exit"));
    let next = wait_for("the next saved version", || {
        let folder = &folder;
        versions(folder)
            .into_iter()
            .find(|id| parents(folder, id) == [played.clone()])
    });
    assert_eq!(heads(&folder), [next]);

    // The restore point is restorable: it is the selected progress.
    fs::write(fixture.saves.join("progress.txt"), "three").unwrap();
    json(fixture.run(
        &["saves", "restore-launch", &fixture.game, &restore, "--local"],
        "exit",
    ));
    assert_eq!(
        fs::read_to_string(fixture.saves.join("progress.txt")).unwrap(),
        "one"
    );
}

#[test]
fn a_restore_point_that_cannot_be_kept_blocks_the_cheat_launch_but_not_a_normal_one() {
    let fixture = Fixture::new(Some("one"));
    let trainer = fixture.trainer(Timing::BeforeGame);
    // No room to write the version: the store path cannot be created.
    fs::write(fixture.data.path().join("save-versions"), []).unwrap();

    let message = failure(fixture.launch(&trainer, "window"));
    assert!(message.contains("使用前恢复点"), "{message}");
    assert!(message.contains("正常启动"), "{message}");
    assert!(fixture.events("started").is_empty(), "no tool was opened: {message}");
    assert_eq!(
        json(fixture.run(&["sessions", &fixture.game], "exit")),
        serde_json::json!([]),
        "no game was started"
    );

    // The original save check still allows a normal launch.
    fs::remove_file(fixture.data.path().join("save-versions")).unwrap();
    json(fixture.run(&["launch", &fixture.game], "exit"));
    wait_for("the normal play session", || {
        let sessions = json(fixture.run(&["sessions", &fixture.game], "exit"));
        sessions[0]["ended_unix_ms"].is_u64().then_some(())
    });
    assert_eq!(
        fs::read_to_string(fixture.saves.join("progress.txt")).unwrap(),
        "one"
    );
}

#[test]
fn a_save_location_that_is_not_configured_is_reported_as_unprotected() {
    let fixture = Fixture::new(None);
    let trainer = fixture.trainer(Timing::Manual);
    let output = fixture.run(
        &[
            "launch",
            &fixture.game,
            "--start-new",
            "--tool",
            &trainer.0,
            "--tool-version",
            &trainer.1,
        ],
        "exit",
    );
    let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
    let receipt = json(output);
    let point = &receipt["restore_point"];
    assert_eq!(point["status"], "unconfigured", "{receipt}");
    assert!(
        point["notice"].as_str().unwrap().contains("无法保护"),
        "{receipt}"
    );
    assert!(stderr.contains("无法保护"), "the player is told: {stderr}");
    assert!(
        !fixture.data.path().join("save-versions").exists(),
        "nothing was stored for a game without a save location"
    );
}

#[test]
fn a_save_location_without_a_save_yet_keeps_nothing_and_does_not_block() {
    let fixture = Fixture::new(None);
    json(fixture.run(
        &["edit", &fixture.game, "--save-dir", fixture.saves.to_str().unwrap()],
        "exit",
    ));
    let trainer = fixture.trainer(Timing::Manual);
    let receipt = json(fixture.run(
        &[
            "launch",
            &fixture.game,
            "--start-new",
            "--tool",
            &trainer.0,
            "--tool-version",
            &trainer.1,
        ],
        "exit",
    ));
    let point = &receipt["restore_point"];
    assert_eq!(point["status"], "no_local_save", "{receipt}");
    assert!(
        point["notice"].as_str().unwrap().contains("尚未生成"),
        "{receipt}"
    );
    assert!(versions(&fixture.versions_folder()).is_empty());
    assert!(!fixture.saves.exists());
}

#[test]
fn without_drive_the_restore_point_is_kept_locally_and_the_old_folder_is_left_alone() {
    let mut fixture = Fixture::without_drive(Some("one"));
    // Stay running until the test ends the play session, so the assertion below cannot race
    // with the save the session writes after play.
    fixture.game = fixture.add(
        &Fixture::powershell(),
        &[
            "-NoProfile",
            "-Command",
            "for ($i = 0; $i -lt 800; $i++) { \
             if (Test-Path -LiteralPath finish.txt) { exit 0 }; \
             Start-Sleep -Milliseconds 50 }; exit 1",
        ],
        true,
    );
    let sync = fixture.data.path().join("旧同步目录");
    fs::create_dir_all(&sync).unwrap();
    json(fixture.run(
        &["saves", "configure", &fixture.game, sync.to_str().unwrap()],
        "exit",
    ));
    let trainer = fixture.trainer(Timing::Manual);
    let receipt = json(fixture.launch(&trainer, "exit"));
    let point = &receipt["restore_point"];
    assert_eq!(point["status"], "created", "{receipt}");
    assert_eq!(point["shared"], false, "{receipt}");
    assert!(
        point["notice"].as_str().unwrap().contains("只保存在本机"),
        "{receipt}"
    );
    let restore = point["version"]["id"].as_str().unwrap().to_owned();
    let folder = fixture.versions_folder();
    assert_eq!(progress(&folder, &restore), "one");
    assert!(
        parents(&folder, &restore).is_empty(),
        "no visible version was inspected, so no source is claimed"
    );
    assert!(
        versions(&sync).is_empty(),
        "the old folder keeps only the saves written after play"
    );

    fixture.finish_game();
    wait_for("the save written after play", || {
        (versions(&sync).len() == 1).then_some(())
    });
}

#[test]
fn opening_a_tool_for_a_running_game_never_claims_a_restore_point() {
    let mut fixture = Fixture::new(Some("one"));
    fixture.game = fixture.add(
        &Fixture::powershell(),
        &[
            "-NoProfile",
            "-Command",
            "for ($i = 0; $i -lt 800; $i++) { \
             if (Test-Path -LiteralPath finish.txt) { exit 0 }; \
             Start-Sleep -Milliseconds 50 }; exit 1",
        ],
        true,
    );
    let trainer = fixture.trainer(Timing::Manual);
    let receipt = json(fixture.launch(&trainer, "exit"));
    assert_eq!(receipt["restore_point"]["status"], "created", "{receipt}");
    let before = versions(&fixture.versions_folder());

    let status = json(fixture.run(
        &["open-tool", &fixture.game, &trainer.0, &trainer.1],
        "exit",
    ));
    assert_eq!(status["state"], "opened", "{status}");
    assert!(
        status["message"]
            .as_str()
            .unwrap()
            .contains("没有使用前恢复点"),
        "{status}"
    );
    assert_eq!(versions(&fixture.versions_folder()), before, "opening while running stores no version");

    fixture.finish_game();
}
