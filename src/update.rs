use anyhow::{Result, ensure};
use base64::{Engine, engine::general_purpose::STANDARD};
use semver::Version;
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File},
    path::Path,
    ptr::{null, null_mut},
};
use windows_sys::Win32::Security::Cryptography::*;

/// The launcher shell in the portable release; the updater restarts it for
/// the trial and to report a failed install.
pub const LAUNCHER: &str = "game-launcher-nsh.exe";
/// The command-line launcher; the desktop shell starts games and sessions with it.
pub const CLI: &str = "game-launcher.exe";
/// The updater worker the shell copies into its staging folder.
pub const UPDATER: &str = "game-launcher-updater.exe";
/// Files every release archive must contain; any other files it carries are
/// installed as well. The shell is started last by the updater.
pub const REQUIRED: [&str; 3] = [LAUNCHER, CLI, UPDATER];

/// Lists the files a release archive installs. A release may add or remove
/// files freely; paths must stay inside the launcher folder, be unique and
/// include the required programs.
pub fn entries(zip: &[u8]) -> Result<Vec<String>> {
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(zip))?;
    let mut seen = std::collections::BTreeSet::new();
    let mut files = Vec::new();
    for i in 0..archive.len() {
        let item = archive.by_index(i)?;
        ensure!(!item.is_symlink(), "Invalid archive entry");
        if item.is_dir() {
            continue;
        }
        let name = item.name()?.into_owned();
        check_entry_path(&name)?;
        ensure!(
            seen.insert(name.to_uppercase()),
            "Duplicate archive entry {name}"
        );
        files.push(name);
    }
    for name in REQUIRED {
        ensure!(
            files.iter().any(|file| file == name),
            "Release archive is missing {name}"
        );
    }
    Ok(files)
}

fn check_entry_path(name: &str) -> Result<()> {
    ensure!(
        name.len() <= 1024 && name.split('/').count() <= 64,
        "Invalid archive path {name}"
    );
    for part in name.split('/') {
        let stem = part
            .split('.')
            .next()
            .unwrap_or_default()
            .trim_end()
            .to_uppercase();
        let device = matches!(
            stem.as_str(),
            "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
        ) || ["COM", "LPT"].iter().any(|prefix| {
            stem.strip_prefix(prefix)
                .is_some_and(|n| n.chars().count() == 1 && "0123456789¹²³".contains(n))
        });
        ensure!(
            !part.is_empty()
                && !part.ends_with([' ', '.'])
                && !device
                && !part
                    .chars()
                    .any(|c| c.is_control() || r#"<>:"\|?*"#.contains(c)),
            "Invalid archive path {name}"
        );
    }
    Ok(())
}

pub const LIMIT: u64 = 128 * 1024 * 1024;
pub const CURRENT: &str = env!("CARGO_PKG_VERSION");
pub const KEY: Option<&str> = if cfg!(debug_assertions) {
    None
} else {
    option_env!("LAUNCHER_UPDATE_PUBLIC_KEY")
};
pub const REPO: &str = "https://github.com/lijie/GameLauncher/releases";

pub fn lock_file(dir: &Path) -> Result<File> {
    fs::create_dir_all(dir)?;
    Ok(File::options()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(dir.join("launcher.lock"))?)
}
pub fn usage(dir: &Path) -> Result<File> {
    let file = lock_file(dir)?;
    file.try_lock_shared()?;
    Ok(file)
}

#[derive(serde::Deserialize, serde::Serialize)]
pub struct Manifest {
    pub version: String,
    pub signature: String,
}
impl Manifest {
    pub fn newer(&self) -> Result<bool> {
        let v = Version::parse(&self.version)?;
        Ok(v.pre.is_empty()
            && v.build.is_empty()
            && v.cmp_precedence(&Version::parse(CURRENT)?).is_gt())
    }
    pub fn url(&self) -> String {
        format!(
            "{REPO}/download/v{0}/GameLauncher-{0}-windows-x64.zip",
            self.version
        )
    }
    pub fn verify(&self, zip: &[u8]) -> Result<()> {
        ensure!(self.newer()? && zip.len() as u64 <= LIMIT, "Invalid update");
        let key = STANDARD.decode(KEY.ok_or_else(|| anyhow::anyhow!("Updates disabled"))?)?;
        let signature = STANDARD.decode(&self.signature)?;
        ensure!(
            key.len() == 72 && key.starts_with(b"ECS1\x20\0\0\0") && signature.len() == 64,
            "Invalid signing material"
        );
        let hash = Sha256::new()
            .chain_update(format!("GameLauncher/windows-x64/{}\n", self.version))
            .chain_update(zip)
            .finalize();
        // Windows CNG expects an ECCPUBLICBLOB and fixed-width big-endian r || s.
        let mut provider = null_mut();
        let mut handle = null_mut();
        unsafe {
            ensure!(
                BCryptOpenAlgorithmProvider(&mut provider, BCRYPT_ECDSA_P256_ALGORITHM, null(), 0)
                    == 0,
                "CNG unavailable"
            );
            let imported = BCryptImportKeyPair(
                provider,
                null_mut(),
                BCRYPT_ECCPUBLIC_BLOB,
                &mut handle,
                key.as_ptr(),
                72,
                0,
            );
            let valid = imported == 0
                && BCryptVerifySignature(
                    handle,
                    null(),
                    hash.as_ptr(),
                    32,
                    signature.as_ptr(),
                    64,
                    0,
                ) == 0;
            if imported == 0 {
                BCryptDestroyKey(handle);
            }
            BCryptCloseAlgorithmProvider(provider, 0);
            ensure!(valid, "更新签名验证失败");
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stable_upgrades_only() {
        for (version, expected) in [
            (CURRENT, false),
            ("0.0.1", false),
            ("99.0.0-rc.1", false),
            ("99.0.0", true),
        ] {
            let m = Manifest {
                version: version.into(),
                signature: String::new(),
            };
            assert_eq!(m.newer().unwrap(), expected);
            assert!(m.verify(b"unsigned").is_err());
        }
    }

    fn archive(entries: &[(&str, &[u8])]) -> Vec<u8> {
        use std::io::Write;
        let mut writer = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        for (name, data) in entries {
            writer
                .start_file(*name, zip::write::SimpleFileOptions::default())
                .unwrap();
            writer.write_all(data).unwrap();
        }
        writer.finish().unwrap().into_inner()
    }

    #[test]
    fn entries_accepts_any_number_of_files() {
        let bytes = archive(&[
            (LAUNCHER, b"shell"),
            (CLI, b"cli"),
            (UPDATER, b"updater"),
            ("nsh/app.json", b"{}"),
            ("extra/new/file.txt", b"extra"),
        ]);
        let files = entries(&bytes).unwrap();
        assert_eq!(files.len(), 5);
        assert!(files.iter().any(|name| name == "extra/new/file.txt"));
    }

    #[test]
    fn entries_rejects_missing_required_files() {
        let bytes = archive(&[(LAUNCHER, b"shell"), ("README.txt", b"readme")]);
        let error = entries(&bytes).unwrap_err().to_string();
        assert!(error.contains(CLI), "{error}");
    }

    #[test]
    fn entries_rejects_unsafe_or_duplicate_paths() {
        let required: [(&str, &[u8]); 3] = [
            (LAUNCHER, b"shell"),
            (CLI, b"cli"),
            (UPDATER, b"updater"),
        ];
        for bad in [
            "../evil.txt",
            "/absolute.txt",
            "nsh/nested/../../../evil.txt",
            "nsh\\app.json",
            "nsh/app.json:stream",
            "nsh/trailing.",
            "nsh/trailing ",
            "CON",
        ] {
            let mut items: Vec<(&str, &[u8])> = required.to_vec();
            items.push((bad, b"x"));
            let error = entries(&archive(&items)).unwrap_err().to_string();
            assert!(error.contains("Invalid archive path"), "{bad}: {error}");
        }
        let mut items: Vec<(&str, &[u8])> = required.to_vec();
        items.push(("dup.txt", b"one"));
        items.push(("DUP.txt", b"two"));
        let error = entries(&archive(&items)).unwrap_err().to_string();
        assert!(error.contains("Duplicate"), "{error}");
    }

    #[test]
    fn concurrent_clients_prevent_install() {
        let d = tempfile::tempdir().unwrap();
        let client = usage(d.path()).unwrap();
        let writer = lock_file(d.path()).unwrap();
        assert!(writer.try_lock().is_err());
        drop(client);
        writer.try_lock().unwrap();
        assert!(usage(d.path()).is_err());
    }
}
