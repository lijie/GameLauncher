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
pub const LAUNCHER: &str = "nsh_game_launcher.exe";
/// The command-line launcher; the desktop shell starts games and sessions with it.
pub const CLI: &str = "game-launcher.exe";
/// The updater worker the shell copies into its staging folder.
pub const UPDATER: &str = "game-launcher-updater.exe";

/// The portable release layout. `FILES[0]` is the shell the updater restarts
/// and `FILES[2]` the updater itself; the shell is replaced last.
pub const FILES: [&str; 17] = [
    LAUNCHER,
    CLI,
    UPDATER,
    "nsh/app.json",
    "nsh/bundle.nshc",
    "dxcompiler.dll",
    "dxcompiler.LICENSE-LLVM.txt",
    "dxcompiler.LICENSE-MIT.txt",
    "dxcompiler.LICENSE-MS.txt",
    "README.txt",
    "import-local-games.md",
    "find-game-cheats.md",
    "find-missing-cheats.md",
    "update-game-cheats.md",
    "organize-local-cheats.md",
    "translate-game-cheats.md",
    "verify-cheat-sources.md",
];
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

    #[test]
    fn portable_layout_matches_the_new_shell_artifacts() {
        assert_eq!(FILES[0], LAUNCHER);
        assert_eq!(FILES[2], UPDATER);
        let mut expected = vec![
            "nsh_game_launcher.exe".to_owned(),
            "game-launcher.exe".to_owned(),
            "game-launcher-updater.exe".to_owned(),
            "nsh/app.json".to_owned(),
            "nsh/bundle.nshc".to_owned(),
            "dxcompiler.dll".to_owned(),
            "dxcompiler.LICENSE-LLVM.txt".to_owned(),
            "dxcompiler.LICENSE-MIT.txt".to_owned(),
            "dxcompiler.LICENSE-MS.txt".to_owned(),
            "README.txt".to_owned(),
        ];
        for prompt in fs::read_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/docs/prompts")).unwrap() {
            let path = prompt.unwrap().path();
            if path.extension().is_some_and(|ext| ext == "md") {
                expected.push(path.file_name().unwrap().to_str().unwrap().to_owned());
            }
        }
        let mut actual: Vec<String> = FILES.iter().map(|name| (*name).to_owned()).collect();
        expected.sort_unstable();
        actual.sort_unstable();
        assert_eq!(actual, expected);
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
