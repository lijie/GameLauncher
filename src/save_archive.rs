use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::env;
use std::fs::{self, File};
use std::io::{self, BufRead, BufReader, Read, Write};
use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};
use windows_sys::Win32::Storage::FileSystem::FILE_ATTRIBUTE_REPARSE_POINT;
use zip::{CompressionMethod, ZipArchive, ZipWriter, write::SimpleFileOptions};

#[derive(Debug, Deserialize, Serialize)]
pub struct SaveVersion {
    pub id: String,
    pub device: String,
    pub created_unix_ms: u64,
}

impl SaveVersion {
    fn new(versioned: bool) -> Result<Self> {
        let created_unix_ms: u64 = SystemTime::now()
            .duration_since(UNIX_EPOCH)?
            .as_millis()
            .try_into()?;
        let device: String = env::var("COMPUTERNAME")
            .unwrap_or_else(|_| "Windows".into())
            .chars()
            .map(|character| {
                if device_character(character) {
                    character
                } else {
                    '_'
                }
            })
            .take(64)
            .collect();
        let mut random = [0; 16];
        getrandom::fill(&mut random)
            .map_err(|error| anyhow::anyhow!("无法生成存档版本 ID：{error}"))?;
        let nonce = u128::from_be_bytes(random);
        Ok(Self {
            id: format!(
                "{}{created_unix_ms}_{nonce:032x}_{device}",
                if versioned { "v2_" } else { "" }
            ),
            device,
            created_unix_ms,
        })
    }

    pub(crate) fn parse(id: &str) -> Option<Self> {
        let mut parts = id.strip_prefix("v2_").unwrap_or(id).splitn(3, '_');
        let timestamp = parts.next()?;
        let nonce = parts.next()?;
        let device = parts.next()?;
        if timestamp.is_empty()
            || !timestamp.bytes().all(|value| value.is_ascii_digit())
            || nonce.len() != 32
            || !nonce.bytes().all(|value| value.is_ascii_hexdigit())
            || !device.chars().all(device_character)
        {
            return None;
        }
        Some(Self {
            id: id.to_owned(),
            device: device.to_owned(),
            created_unix_ms: timestamp.parse().ok()?,
        })
    }

    pub(crate) fn filename(&self) -> String {
        format!("{}.zip", self.id)
    }

    pub(crate) fn has_lineage(&self) -> bool {
        self.id.starts_with("v2_")
    }

    pub(crate) fn newest_first(&self, other: &Self) -> std::cmp::Ordering {
        (other.created_unix_ms, &other.id).cmp(&(self.created_unix_ms, &self.id))
    }
}

#[derive(Default, Deserialize, Serialize)]
pub(crate) struct SaveLineage {
    pub parents: Vec<String>,
}

pub(crate) fn lineage(path: &Path, version: &SaveVersion) -> Result<SaveLineage> {
    if !version.has_lineage() {
        return Ok(SaveLineage::default());
    }
    let archive = ZipArchive::new(BufReader::new(File::open(path)?))?;
    let lineage: SaveLineage = serde_json::from_slice(archive.comment())?;
    ensure!(
        lineage
            .parents
            .iter()
            .all(|id| id != &version.id && SaveVersion::parse(id).is_some()),
        "存档版本的接续来源无效"
    );
    Ok(lineage)
}

fn device_character(character: char) -> bool {
    character.is_alphanumeric() || character == '_' || character == '-'
}

pub(crate) fn list(directory: &Path) -> Result<Vec<SaveVersion>> {
    let mut versions = Vec::new();
    for entry in fs::read_dir(directory)
        .with_context(|| format!("无法读取存档版本目录 {}", directory.display()))?
    {
        let entry = entry?;
        if entry.file_type()?.is_file()
            && let Some(version) = entry
                .file_name()
                .to_str()
                .and_then(|name| name.strip_suffix(".zip"))
                .and_then(SaveVersion::parse)
        {
            versions.push(version);
        }
    }
    versions.sort_unstable_by(SaveVersion::newest_first);
    Ok(versions)
}

pub(crate) fn publish(source: &Path, directory: &Path) -> Result<SaveVersion> {
    Ok(capture(source, directory, None)?.0)
}

pub(crate) fn capture(
    source: &Path,
    directory: &Path,
    lineage: Option<&SaveLineage>,
) -> Result<(SaveVersion, Option<String>)> {
    ensure!(
        local_save_exists(source)?,
        "存档位置尚未生成：{}",
        source.display()
    );
    let version = SaveVersion::new(lineage.is_some())?;
    // Publish the final name on the same volume only after the ZIP has been written and closed.
    let mut staging = tempfile::Builder::new()
        .prefix(".save-")
        .suffix(".tmp")
        .tempfile_in(directory)
        .with_context(|| format!("无法写入存档版本目录 {}", directory.display()))?;
    let mut zip = ZipWriter::new(staging.as_file_mut());
    if let Some(lineage) = lineage {
        let comment = serde_json::to_string(lineage)?;
        ensure!(comment.len() <= u16::MAX.into(), "存档接续来源过多");
        zip.set_comment(comment)?;
    }
    let mut hash = Sha256::new();
    let has_entries = read_directory(source, source, Some(&mut zip), &mut hash)?;
    zip.finish()?.sync_all()?;
    staging
        .persist_noclobber(directory.join(version.filename()))
        .context("无法发布存档版本")?;
    Ok((version, has_entries.then(|| digest_text(hash))))
}

pub(crate) fn fingerprint(path: &Path) -> Result<Option<String>> {
    if !local_save_exists(path)? {
        return Ok(None);
    }
    let mut hash = Sha256::new();
    let has_entries = read_directory(path, path, None, &mut hash)?;
    Ok(has_entries.then(|| digest_text(hash)))
}

fn digest_text(hash: Sha256) -> String {
    hash.finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn read_directory(
    source: &Path,
    directory: &Path,
    mut zip: Option<&mut ZipWriter<&mut File>>,
    hash: &mut Sha256,
) -> Result<bool> {
    let mut entries = fs::read_dir(directory)?.collect::<io::Result<Vec<_>>>()?;
    entries.sort_unstable_by_key(|entry| entry.file_name());
    let has_entries = !entries.is_empty();
    for entry in entries {
        let path = entry.path();
        let metadata = fs::symlink_metadata(&path)?;
        ensure_regular(&metadata, &path)?;
        let name = path
            .strip_prefix(source)?
            .iter()
            .map(|part| {
                let name = part.to_str().context("存档文件名包含无效字符")?;
                ensure!(
                    valid_windows_name(name),
                    "存档中包含无效路径：{}",
                    path.display()
                );
                Ok(name)
            })
            .collect::<Result<Vec<_>>>()?
            .join("/");
        hash.update([u8::from(metadata.is_dir())]);
        hash.update((name.len() as u64).to_le_bytes());
        hash.update(name.as_bytes());
        if metadata.is_dir() {
            if let Some(zip) = zip.as_deref_mut() {
                zip.add_directory(format!("{name}/"), SimpleFileOptions::default())?;
            }
            read_directory(source, &path, zip.as_deref_mut(), hash)?;
        } else {
            let length = metadata.len();
            hash.update(length.to_le_bytes());
            if let Some(zip) = zip.as_deref_mut() {
                zip.start_file(
                    name,
                    SimpleFileOptions::default()
                        .compression_method(CompressionMethod::Deflated)
                        .large_file(length >= u64::from(u32::MAX)),
                )?;
            }
            let mut file = BufReader::new(File::open(&path)?);
            let mut buffer = [0; 32 * 1024];
            let mut read = 0;
            loop {
                let count = file.read(&mut buffer)?;
                if count == 0 {
                    break;
                }
                read += count as u64;
                hash.update(&buffer[..count]);
                if let Some(zip) = zip.as_deref_mut() {
                    zip.write_all(&buffer[..count])?;
                }
            }
            ensure!(
                read == length,
                "读取时存档文件大小发生变化：{}",
                path.display()
            );
        }
    }
    Ok(has_entries)
}

pub(crate) fn restore(
    version_directory: &Path,
    id: &str,
    save_directory: &Path,
    backup_directory: &Path,
) -> Result<Option<String>> {
    let version = SaveVersion::parse(id).context("无效的存档版本 ID")?;
    let archive = version_directory.join(format!("{}.zip", version.id));
    let source = File::open(&archive).with_context(|| {
        format!(
            "无法读取存档版本，请在 Drive 中确认已同步：{}",
            archive.display()
        )
    })?;
    let parent = save_directory
        .parent()
        .context("存档位置不能是磁盘根目录")?;
    fs::create_dir_all(parent)?;
    let staging = tempfile::Builder::new()
        .prefix(".game-save-restore-")
        .tempdir_in(parent)?;
    let restored = staging.path().join("restored");
    fs::create_dir(&restored)?;
    extract(source, &restored).context("存档版本不完整或不可读取")?;
    let fingerprint = fingerprint(&restored)?;

    if !local_save_exists(save_directory)? {
        fs::rename(&restored, save_directory).context("无法写入本机存档")?;
        return Ok(fingerprint);
    }

    fs::create_dir_all(backup_directory)?;
    publish(save_directory, backup_directory).context("无法备份本机存档")?;
    let previous = staging.path().join("previous");
    fs::rename(save_directory, &previous).context("无法移出原本机存档")?;
    if let Err(error) = fs::rename(&restored, save_directory) {
        if let Err(rollback) = fs::rename(&previous, save_directory) {
            let recovery = staging.keep().join("previous");
            bail!(
                "无法写入存档：{error}。原目录恢复失败：{rollback}。原存档保留在 {}",
                recovery.display()
            );
        }
        return Err(error).context("无法写入本机存档");
    }
    Ok(fingerprint)
}

pub(crate) fn copy_version(source: &Path, destination: &Path) -> Result<()> {
    let mut input = File::open(source)?;
    let verify_existing = || -> Result<()> {
        let output = File::open(destination)?;
        let input = File::open(source)?;
        ensure!(
            input.metadata()?.len() == output.metadata()?.len(),
            "已有的存档版本不完整：{}",
            destination.display()
        );
        let digest = |file| -> Result<_> {
            let mut hash = Sha256::new();
            let mut file = BufReader::new(file);
            loop {
                let bytes = file.fill_buf()?;
                if bytes.is_empty() {
                    break;
                }
                hash.update(bytes);
                let count = bytes.len();
                file.consume(count);
            }
            Ok(hash.finalize())
        };
        ensure!(
            digest(input)? == digest(output)?,
            "同一存档版本 ID 的文件内容不同：{}",
            destination.display()
        );
        Ok(())
    };
    if destination.try_exists()? {
        return verify_existing();
    }
    let mut staging = tempfile::Builder::new()
        .prefix(".save-")
        .suffix(".tmp")
        .tempfile_in(destination.parent().context("存档版本缺少父目录")?)?;
    io::copy(&mut input, staging.as_file_mut())?;
    staging.as_file().sync_all()?;
    match staging.persist_noclobber(destination) {
        Ok(_) => Ok(()),
        Err(error) if error.error.kind() == io::ErrorKind::AlreadyExists => verify_existing(),
        Err(error) => Err(error).context("无法写入 Drive 目录"),
    }
}

fn extract(source: File, directory: &Path) -> Result<()> {
    let mut archive = ZipArchive::new(BufReader::new(source))?;
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index)?;
        ensure!(
            !entry.is_symlink() && (entry.is_dir() || entry.is_file()),
            "存档中包含链接或特殊文件"
        );
        let name = entry.name()?;
        let name = name.strip_suffix('/').unwrap_or(&name);
        let mut output = PathBuf::from(directory);
        for part in name.split('/') {
            ensure!(valid_windows_name(part), "存档中包含无效路径：{name}");
            output.push(part);
        }
        if entry.is_dir() {
            fs::create_dir_all(&output)?;
        } else {
            fs::create_dir_all(output.parent().context("存档文件缺少上级目录")?)?;
            let mut file = File::create_new(output)?;
            io::copy(&mut entry, &mut file)?;
            file.sync_all()?;
        }
    }
    Ok(())
}

fn valid_windows_name(part: &str) -> bool {
    if part.is_empty()
        || part.ends_with(['.', ' '])
        || part
            .chars()
            .any(|value| value.is_control() || r#"<>:"\|?*"#.contains(value))
    {
        return false;
    }
    let stem = part
        .split('.')
        .next()
        .unwrap_or_default()
        .trim_end()
        .to_ascii_uppercase();
    if matches!(
        stem.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
    ) {
        return false;
    }
    !["COM", "LPT"].into_iter().any(|prefix| {
        stem.strip_prefix(prefix).is_some_and(|suffix| {
            matches!(
                suffix,
                "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
            )
        })
    })
}

pub(crate) fn local_save_exists(path: &Path) -> Result<bool> {
    match fs::symlink_metadata(path) {
        Ok(metadata) => {
            ensure_regular(&metadata, path)?;
            ensure!(
                metadata.is_dir(),
                "存档位置必须是文件夹：{}",
                path.display()
            );
            Ok(true)
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(error) => {
            Err(error).with_context(|| format!("无法读取本机存档位置 {}", path.display()))
        }
    }
}

fn ensure_regular(metadata: &fs::Metadata, path: &Path) -> Result<()> {
    ensure!(
        metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT == 0
            && (metadata.is_dir() || metadata.is_file()),
        "存档目录包含链接或特殊文件：{}",
        path.display()
    );
    Ok(())
}
