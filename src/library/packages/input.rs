use anyhow::{Context, Result, ensure};
use std::{
    collections::BTreeSet,
    fs::{self, File},
    io::Read,
    os::windows::fs::MetadataExt,
    path::Path,
};
use windows_sys::Win32::Storage::FileSystem::FILE_ATTRIBUTE_REPARSE_POINT;

pub(super) const LIMIT: u64 = 256 * 1024 * 1024;
const MAX_FILES: usize = 4096;

pub(super) fn check_path(path: &str) -> Result<()> {
    ensure!(
        path.len() <= 1024 && path.split('/').count() <= 64,
        "路径过长"
    );
    for part in path.split('/') {
        let stem = part.split('.').next().unwrap().trim_end().to_uppercase();
        let device = matches!(
            stem.as_str(),
            "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
        ) || ["COM", "LPT"].iter().any(|p| {
            stem.strip_prefix(p)
                .is_some_and(|n| n.chars().count() == 1 && "0123456789¹²³".contains(n))
        });
        ensure!(
            !part.is_empty()
                && !part.ends_with([' ', '.'])
                && !device
                && !part
                    .chars()
                    .any(|c| c.is_control() || r#"<>:"\|?*"#.contains(c)),
            "非法相对路径 {path}"
        );
    }
    Ok(())
}

pub(super) fn check_files<'a>(files: impl IntoIterator<Item = &'a str>) -> Result<()> {
    check_tree(
        files,
        BTreeSet::from(["MANIFEST.JSON".to_owned(), "README.MD".to_owned()]),
    )
}

pub(super) fn check_tree<'a>(
    files: impl IntoIterator<Item = &'a str>,
    mut seen: BTreeSet<String>,
) -> Result<()> {
    let limit = MAX_FILES + seen.len();
    for file in files {
        check_path(file)?;
        ensure!(seen.insert(file.to_uppercase()), "重复路径 {file}");
        ensure!(seen.len() <= limit, "文件过多");
    }
    for path in &seen {
        for (i, _) in path.match_indices('/') {
            ensure!(!seen.contains(&path[..i]), "文件与目录重名");
        }
    }
    Ok(())
}

pub(super) fn check_disk(path: &Path) -> Result<()> {
    for part in std::path::absolute(path)?.ancestors() {
        ensure!(
            fs::symlink_metadata(part)?.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT == 0,
            "不允许重解析点"
        );
    }
    Ok(())
}

fn open_original(path: &Path) -> Result<File> {
    use std::os::windows::{fs::OpenOptionsExt, io::AsRawHandle};
    use windows_sys::Win32::Storage::FileSystem::{
        BY_HANDLE_FILE_INFORMATION, FILE_FLAG_OPEN_REPARSE_POINT, GetFileInformationByHandle,
    };
    let file = File::options()
        .read(true)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)?;
    let mut info = BY_HANDLE_FILE_INFORMATION::default();
    // The file owns the handle for this call and info points to writable storage.
    if unsafe { GetFileInformationByHandle(file.as_raw_handle(), &mut info) } == 0 {
        return Err(std::io::Error::last_os_error().into());
    }
    ensure!(
        info.nNumberOfLinks == 1 && info.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT == 0,
        "不允许链接文件"
    );
    Ok(file)
}

pub(super) fn read_disk(path: &Path, remaining: &mut u64) -> Result<Vec<u8>> {
    check_disk(path)?;
    let file = open_original(path)?;
    let meta = file.metadata()?;
    ensure!(meta.is_file() && meta.len() <= *remaining, "文件异常或超限");
    let mut bytes = Vec::new();
    file.take(*remaining + 1).read_to_end(&mut bytes)?;
    ensure!(bytes.len() as u64 == meta.len(), "读取时文件发生变化");
    *remaining -= meta.len();
    Ok(bytes)
}
pub(super) fn list(root: &Path) -> Result<Vec<String>> {
    list_filtered(root, |path| {
        !path.eq_ignore_ascii_case("README.md") && !private_path(path)
    })
}

pub(super) fn list_filtered(root: &Path, include: impl Fn(&str) -> bool) -> Result<Vec<String>> {
    check_disk(root)?;
    let mut dirs = vec![root.to_owned()];
    let mut files = Vec::new();
    let mut count = 0;
    while let Some(dir) = dirs.pop() {
        for item in fs::read_dir(dir)? {
            count += 1;
            ensure!(count <= MAX_FILES, "文件过多");
            let path = item?.path();
            check_disk(&path)?;
            let relative = path
                .strip_prefix(root)?
                .to_str()
                .context("无效文件名")?
                .replace('\\', "/");
            check_path(&relative)?;
            if !include(&relative) {
                continue;
            }
            if path.is_dir() {
                dirs.push(path)
            } else {
                files.push(relative)
            }
        }
    }
    Ok(files)
}

pub(super) fn private_path(path: &str) -> bool {
    path.to_lowercase().split('/').any(|p| {
        let stem = p.split('.').next().unwrap_or_default();
        matches!(
            stem,
            "logs"
                | "log"
                | "cache"
                | "caches"
                | "credential"
                | "credentials"
                | "secrets"
                | "machine"
                | "localsettings"
                | "machinesettings"
        ) || matches!(p, ".env" | ".cache" | ".git" | ".ssh")
            || p.starts_with(".env.")
            || p.ends_with(".log")
            || p.contains(".log.")
    })
}

pub(super) fn archive(path: &Path) -> Result<std::collections::BTreeMap<String, Vec<u8>>> {
    let file = open_original(path)?;
    ensure!(file.metadata()?.len() <= LIMIT, "压缩包超限");
    const CORRUPT: &str = "ZIP 压缩包已损坏或不是有效的 ZIP 文件";
    let mut zip = zip::ZipArchive::new(file).context(CORRUPT)?;
    ensure!(
        zip.len() <= MAX_FILES && !zip.has_duplicate_names() && !zip.has_overlapping_entries()?,
        "压缩包条目异常"
    );
    zip.validate_header_consistency().context(CORRUPT)?;
    let mut remaining = LIMIT;
    let mut contents = std::collections::BTreeMap::new();
    let mut names = BTreeSet::new();
    for i in 0..zip.len() {
        let item = zip.by_index(i).context(CORRUPT)?;
        ensure!(
            !item.is_symlink() && item.external_attributes() & FILE_ATTRIBUTE_REPARSE_POINT == 0,
            "不接受链接"
        );
        let name = item.name()?.into_owned();
        let key = name.strip_suffix('/').unwrap_or(&name);
        check_path(key)?;
        ensure!(names.insert(key.to_uppercase()), "重复路径");
        let size = item.size();
        if item.is_dir() {
            ensure!(size == 0, "目录异常");
            continue;
        }
        ensure!(size <= remaining, "解压超限");
        remaining -= size;
        let mut bytes = Vec::new();
        item.take(size + 1)
            .read_to_end(&mut bytes)
            .with_context(|| format!("ZIP 压缩包已损坏：无法解压 {name}"))?;
        ensure!(bytes.len() as u64 == size, "解压长度异常");
        contents.insert(name, bytes);
    }
    Ok(contents)
}
