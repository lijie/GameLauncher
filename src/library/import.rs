use super::*;
use anyhow::ensure;
use std::collections::BTreeMap;
use std::io::BufRead;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Record {
    name: String,
    exe: PathBuf,
    shared_id: Option<String>,
    args: Option<Vec<String>>,
    cwd: Option<PathBuf>,
    save_dir: Option<PathBuf>,
    cover: Option<PathBuf>,
}

#[derive(Serialize)]
pub struct InventoryItem {
    id: i64,
    shared_id: String,
    name: String,
    exe: Option<PathBuf>,
    args: Vec<String>,
    cwd: Option<PathBuf>,
    save_dir: Option<PathBuf>,
    has_cover: bool,
}

impl Library {
    pub fn import_inventory(&self, games: &[Game]) -> Result<Vec<InventoryItem>> {
        games
            .iter()
            .map(|g| {
                let install = g
                    .installed
                    .then(|| self.game_details(g.id))
                    .transpose()?
                    .map(|d| d.installation);
                Ok(InventoryItem {
                    id: g.id,
                    shared_id: self.shared_entry_id(g.id)?,
                    name: g.title.clone(),
                    exe: install.as_ref().map(|i| i.executable.clone()),
                    args: install.as_ref().map(|i| i.args.clone()).unwrap_or_default(),
                    cwd: install.as_ref().and_then(|i| i.working_directory.clone()),
                    save_dir: install.and_then(|i| i.save_directory),
                    has_cover: g.has_cover,
                })
            })
            .collect()
    }
}

#[derive(Default, Serialize)]
struct RowReport {
    line: usize,
    name: String,
    status: &'static str,
    changes: Vec<&'static str>,
    warnings: Vec<String>,
    reason: Option<String>,
}

#[derive(Default, Serialize)]
pub struct Report {
    dry_run: bool,
    total: usize,
    counts: BTreeMap<&'static str, usize>,
    warnings: usize,
    rows: Vec<RowReport>,
}

impl Report {
    pub fn has_failures(&self) -> bool {
        self.counts["failed"] > 0
    }
    pub fn print(&self) {
        println!("{}", if self.dry_run { "Dry run" } else { "Import" });
        for r in &self.rows {
            println!(
                "{} {} {} {} {}",
                r.line,
                r.status,
                r.name,
                r.changes.join(", "),
                r.reason.as_deref().unwrap_or("")
            );
            for warning in &r.warnings {
                println!("  Warning: {warning}");
            }
        }
        println!("Total: {}", self.total);
        for (status, count) in &self.counts {
            println!("{status}: {count}");
        }
        println!("Warnings: {}", self.warnings);
    }
}

pub fn run(
    directory: &Path,
    input: impl BufRead,
    base: &Path,
    overwrite: bool,
    dry_run: bool,
) -> Result<Report> {
    // Use SQLite's online backup to include committed WAL data without opening
    // the real library for migration, session recovery or synchronization.
    let scratch = dry_run.then(tempfile::tempdir).transpose()?;
    let mut library = if let Some(tmp) = &scratch {
        let source = directory.join("library.sqlite3");
        if source.try_exists()? {
            Connection::open_with_flags(source, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?
                .backup("main", tmp.path().join("library.sqlite3"), None)?;
        }
        Library::open(tmp.path())?
    } else {
        Library::open(directory)?
    };
    let mut report = Report {
        dry_run,
        ..Default::default()
    };
    for key in [
        "added",
        "linked",
        "updated",
        "unchanged",
        "skipped",
        "failed",
    ] {
        report.counts.insert(key, 0);
    }
    for (index, line) in input.split(b'\n').enumerate() {
        let bytes = line?;
        let mut bytes = bytes.as_slice();
        if index == 0 {
            bytes = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes);
        }
        if bytes.iter().all(u8::is_ascii_whitespace) {
            continue;
        }
        let mut row = RowReport {
            line: index + 1,
            ..Default::default()
        };
        let result = (|| -> Result<_> {
            let record: Record = serde_json::from_slice(bytes)?;
            row.name = record.name.clone();
            apply(&mut library, record, base, overwrite, &mut row)
        })();
        row.status = match result {
            Ok(status) => status,
            Err(e) => {
                row.reason = Some(format!("{e:#}"));
                row.changes.clear();
                "failed"
            }
        };
        *report.counts.entry(row.status).or_default() += 1;
        report.warnings += row.warnings.len();
        report.rows.push(row);
    }
    report.total = report.rows.len();
    if !dry_run
        && report
            .rows
            .iter()
            .any(|r| r.changes.iter().any(|f| matches!(*f, "name" | "cover")))
    {
        if let Err(e) = library.sync_configured_entries() {
            report.warnings += 1;
            eprintln!("Library sync: {e:#}");
        }
    }
    Ok(report)
}

fn nonempty(path: Option<PathBuf>) -> Option<PathBuf> {
    path.filter(|p| !p.as_os_str().to_string_lossy().trim().is_empty())
}

fn folder(path: Option<PathBuf>, label: &str) -> Result<Option<String>> {
    nonempty(path)
        .map(|p| {
            ensure!(p.is_absolute(), "{label} must be absolute");
            directory_path(p, label)
        })
        .transpose()
}

fn path_key(path: &str) -> String {
    path.trim_start_matches(r"\\?\")
        .replace('/', "\\")
        .to_lowercase()
}

fn title_key(name: &str) -> String {
    name.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

enum Target {
    New,
    Existing(i64),
    Skip(&'static str),
}

fn resolve(db: &Connection, shared: Option<&str>, exe: &str, name: &str) -> Result<Target> {
    let mut query = db.prepare_cached(
        "SELECT g.id, r.entry_id, g.title, i.executable, g.archived
         FROM games g JOIN entry_revisions r ON r.game_id=g.id
         LEFT JOIN installations i ON i.game_id=g.id
         WHERE g.id NOT IN (SELECT source_id FROM entry_links)",
    )?;
    let mut rows = query.query([])?;
    let mut by_id = None;
    let mut by_path = None;
    let mut same_name = false;
    let key = path_key(exe);
    let title = title_key(name);
    while let Some(row) = rows.next()? {
        let id = row.get::<_, i64>(0)?;
        let archived = row.get::<_, bool>(4)?;
        let path: Option<String> = row.get(3)?;
        let matches = path.as_ref().is_some_and(|p| path_key(p) == key);
        if matches && by_path.replace((id, archived)).is_some() {
            return Ok(Target::Skip("Multiple entries use this executable"));
        }
        if shared == Some(row.get::<_, String>(1)?.as_str()) {
            by_id = Some((id, archived, path.is_some() && !matches));
        }
        same_name |= title_key(&row.get::<_, String>(2)?) == title;
    }
    if shared.is_some() {
        let (id, archived, different_path) = by_id.context("Unknown shared_id")?;
        if different_path || by_path.is_some_and(|(other, _)| other != id) {
            return Ok(Target::Skip("shared_id conflicts with local installation"));
        }
        by_path = Some((id, archived));
    }
    Ok(match by_path {
        Some((_, true)) => Target::Skip("Archived entry"),
        Some((id, false)) => Target::Existing(id),
        None if same_name => Target::Skip("Same name, confirm shared_id or add separately"),
        None => Target::New,
    })
}

fn apply(
    library: &mut Library,
    record: Record,
    base: &Path,
    overwrite: bool,
    row: &mut RowReport,
) -> Result<&'static str> {
    let name = game_title(&record.name)?;
    ensure!(record.exe.is_absolute(), "exe must be absolute");
    let exe = executable_path(record.exe)?;
    ensure!(Path::new(&exe).is_file(), "Executable not found: {exe}");
    let cwd = folder(record.cwd, "cwd")?;
    let save = folder(record.save_dir, "save_dir")?;
    let args = record.args.unwrap_or_default();
    let shared = record
        .shared_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let tx = library
        .0
        .transaction_with_behavior(TransactionBehavior::Immediate)?;
    let id = match resolve(&tx, shared, &exe, name)? {
        Target::Skip(reason) => {
            row.reason = Some(reason.into());
            return Ok("skipped");
        }
        Target::New => None,
        Target::Existing(id) => Some(id),
    };
    let old = id
        .map(|id| {
            tx.query_row(
                "SELECT title, cover IS NOT NULL FROM games WHERE id=?1",
                [id],
                |r| Ok((r.get::<_, String>(0)?, r.get::<_, bool>(1)?)),
            )
        })
        .transpose()?;
    let installed = if let Some(id) = id {
        let exists: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM installations WHERE game_id=?1)",
            [id],
            |r| r.get(0),
        )?;
        exists
            .then(|| game_details(&tx, id))
            .transpose()?
            .map(|d| d.installation)
    } else {
        None
    };
    let rename = old
        .as_ref()
        .is_none_or(|(title, _)| (overwrite || title.trim().is_empty()) && name != title);
    if rename {
        row.changes.push("name");
    }
    let mut cover = None;
    let has_cover = old.is_some_and(|(_, has)| has);
    if (overwrite || !has_cover)
        && let Some(file) = nonempty(record.cover)
    {
        let path = base.join(file);
        match read_cover(&path) {
            Ok(bytes) => {
                let same = has_cover
                    && tx.query_row(
                        "SELECT cover=?2 FROM games WHERE id=?1",
                        params![id, bytes],
                        |r| r.get::<_, bool>(0),
                    )?;
                if !same {
                    row.changes.push("cover");
                    cover = Some(bytes);
                }
            }
            Err(e) => row.warnings.push(format!("{}: {e:#}", path.display())),
        }
    }
    let linked = installed.is_none();
    if linked {
        row.changes.push("exe");
    }
    let mut install = installed.unwrap_or_else(|| Installation {
        executable: exe.into(),
        args: vec![],
        working_directory: None,
        save_directory: None,
    });
    if !args.is_empty() && (overwrite || install.args.is_empty()) && install.args != args {
        row.changes.push("args");
        install.args = args;
    }
    for (label, value, slot) in [
        ("cwd", cwd, &mut install.working_directory),
        ("save_dir", save, &mut install.save_directory),
    ] {
        if let Some(path) = value
            && (overwrite || slot.is_none())
            && slot
                .as_ref()
                .is_none_or(|p| path_key(&p.to_string_lossy()) != path_key(&path))
        {
            if label == "save_dir" && !Path::new(&path).exists() {
                row.warnings
                    .push(format!("Save directory does not exist: {path}"));
            }
            *slot = Some(path.into());
            row.changes.push(label);
        }
    }
    if row.changes.is_empty() {
        return Ok("unchanged");
    }
    let (id, status) = if let Some(id) = id {
        ensure_game_idle(&tx, id)?;
        if rename || cover.is_some() {
            tx.execute(
                "UPDATE games SET title=COALESCE(?2,title), cover=COALESCE(?3,cover) WHERE id=?1",
                params![id, rename.then_some(name), cover],
            )?;
        }
        (id, if linked { "linked" } else { "updated" })
    } else {
        tx.execute(
            "INSERT INTO games(title,cover,added_unix_ms) VALUES(?1,?2,?3)",
            params![name, cover, unix_ms()?],
        )?;
        (tx.last_insert_rowid(), "added")
    };
    if row
        .changes
        .iter()
        .any(|f| matches!(*f, "exe" | "args" | "cwd" | "save_dir"))
    {
        tx.execute("INSERT INTO installations(game_id,executable,args,working_directory,save_directory)
            VALUES(?1,?2,?3,?4,?5) ON CONFLICT(game_id) DO UPDATE SET
            args=excluded.args, working_directory=excluded.working_directory, save_directory=excluded.save_directory",
            params![id,install.executable.to_str(),serde_json::to_string(&install.args)?,
                install.working_directory.as_deref().and_then(Path::to_str),
                install.save_directory.as_deref().and_then(Path::to_str)])?;
    }
    tx.commit()?;
    Ok(status)
}
