//! SteamGridDB online covers ported from `desktop/src/online_covers.rs`.
//!
//! The API key lives in Windows Credential Manager; searches and cover lookups go
//! through HTTPS to SteamGridDB and only images on approved hosts are downloaded.

use crate::types::{GameMatch, GameSave, Grid, OnlineCover};
use game_launcher::{CoverEdit, CoverImage};
use nsh_core::prelude::{JsError, blocking};
use reqwest::{Client, Response, StatusCode, Url};
use serde::{Deserialize, de::DeserializeOwned};
use std::io;
use std::sync::OnceLock;
use std::time::Duration;
use windows_sys::Win32::Foundation::ERROR_NOT_FOUND;
use windows_sys::Win32::UI::Shell::ShellExecuteW;
use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows_sys::Win32::Security::Credentials::{
    CRED_PERSIST_LOCAL_MACHINE, CRED_TYPE_GENERIC, CREDENTIALW, CredDeleteW, CredFree, CredReadW,
    CredWriteW,
};

const API: &str = "https://www.steamgriddb.com/api/v2";
const MAX_IMAGE: usize = 8 * 1024 * 1024;
const KEY_PAGE: &str = "https://www.steamgriddb.com/profile/preferences/api";

/// Why a lookup failed: the player's configuration, or the request to SteamGridDB.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LookupKind {
    Request,
    Configuration,
}

/// A lookup failure the UI shows as a message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LookupError {
    pub kind: LookupKind,
    pub message: &'static str,
}

impl LookupError {
    fn request(message: &'static str) -> Self {
        Self {
            kind: LookupKind::Request,
            message,
        }
    }

    fn configuration(message: &'static str) -> Self {
        Self {
            kind: LookupKind::Configuration,
            message,
        }
    }

    /// The JS error carrying the message and its `kind`.
    pub fn into_js(self) -> JsError {
        let kind = match self.kind {
            LookupKind::Request => "request",
            LookupKind::Configuration => "configuration",
        };
        JsError::Error(self.message.to_owned()).with("kind", kind)
    }
}

fn credential_name() -> Vec<u16> {
    "GameLauncher/SteamGridDB"
        .encode_utf16()
        .chain([0])
        .collect()
}

fn credential_missing(error: &io::Error) -> bool {
    error.raw_os_error() == Some(ERROR_NOT_FOUND as i32)
}

fn api_key() -> io::Result<Option<String>> {
    let name = credential_name();
    let mut credential = std::ptr::null_mut();
    // CredReadW returns an allocation owned by the caller until CredFree.
    if unsafe { CredReadW(name.as_ptr(), CRED_TYPE_GENERIC, 0, &mut credential) } == 0 {
        let error = io::Error::last_os_error();
        return if credential_missing(&error) {
            Ok(None)
        } else {
            Err(error)
        };
    }
    let key = unsafe {
        let value = &*credential;
        let bytes = if value.CredentialBlobSize == 0 {
            &[][..]
        } else {
            std::slice::from_raw_parts(value.CredentialBlob, value.CredentialBlobSize as usize)
        };
        let key = String::from_utf8(bytes.to_vec());
        CredFree(credential.cast());
        key
    };
    key.map(Some).map_err(io::Error::other)
}

/// Whether a SteamGridDB API key is stored on this machine.
pub fn cover_configured() -> Result<bool, String> {
    api_key()
        .map(|key| key.is_some())
        .map_err(|error| error.to_string())
}

/// A key must be 1 to 256 printable ASCII characters.
fn valid_key(key: &str) -> bool {
    let bytes = key.as_bytes();
    !bytes.is_empty()
        && bytes.len() <= 256
        && bytes.iter().all(|byte| byte.is_ascii_graphic())
}

/// Stores `key` in Windows Credential Manager, or clears it when `None`.
pub fn configure_cover_key(key: Option<String>) -> Result<(), String> {
    let mut name = credential_name();
    if let Some(key) = key.as_deref() {
        let key = key.trim();
        if !valid_key(key) {
            return Err("请输入有效的 SteamGridDB API Key".into());
        }
        let mut bytes = key.as_bytes().to_vec();
        let credential = CREDENTIALW {
            Type: CRED_TYPE_GENERIC,
            TargetName: name.as_mut_ptr(),
            CredentialBlobSize: bytes.len() as u32,
            CredentialBlob: bytes.as_mut_ptr(),
            Persist: CRED_PERSIST_LOCAL_MACHINE,
            ..Default::default()
        };
        // The name and key buffers remain valid for the full call.
        if unsafe { CredWriteW(&credential, 0) } != 0 {
            return Ok(());
        }
    } else if unsafe { CredDeleteW(name.as_ptr(), CRED_TYPE_GENERIC, 0) } != 0 {
        return Ok(());
    }
    let error = io::Error::last_os_error();
    if key.is_none() && credential_missing(&error) {
        return Ok(());
    }
    Err(format!("无法更新本机 API Key · {error}"))
}

/// Opens the SteamGridDB API settings page in the default browser.
pub fn open_cover_key_page() -> Result<(), String> {
    let url: Vec<u16> = KEY_PAGE.encode_utf16().chain([0]).collect();
    // SAFETY: the URL buffer stays valid for the call.
    let result = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            std::ptr::null(),
            url.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            SW_SHOWNORMAL,
        )
    };
    if result as isize <= 32 {
        crate::logs::warn("covers", "无法打开 SteamGridDB API 设置页");
        return Err("无法打开 SteamGridDB API 设置页".to_owned());
    }
    Ok(())
}

fn client() -> Result<&'static Client, LookupError> {
    static CLIENT: OnceLock<Result<Client, reqwest::Error>> = OnceLock::new();
    CLIENT
        .get_or_init(|| {
            Client::builder()
                .timeout(Duration::from_secs(6))
                .redirect(reqwest::redirect::Policy::none())
                .user_agent("GameLauncher/0.1")
                .build()
        })
        .as_ref()
        .map_err(|error| {
            crate::logs::warn("covers", &format!("无法初始化在线封面连接 · {error}"));
            LookupError::request("无法初始化在线封面连接")
        })
}

async fn read_body(mut response: Response, limit: usize) -> Result<Vec<u8>, LookupError> {
    let mut body = Vec::new();
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|error| {
            crate::logs::warn("covers", &format!("无法读取 SteamGridDB 响应 · {error}"));
            LookupError::request("无法读取 SteamGridDB 响应")
        })?
    {
        if chunk.len() > limit - body.len() {
            return Err(LookupError::request("SteamGridDB 响应过大"));
        }
        body.extend_from_slice(&chunk);
    }
    Ok(body)
}

#[derive(Deserialize)]
struct ApiResponse<T> {
    success: bool,
    data: Option<Vec<T>>,
}

async fn api_list<T: DeserializeOwned>(url: Url) -> Result<Vec<T>, LookupError> {
    let key = api_key()
        .map_err(|error| {
            crate::logs::warn("covers", &format!("无法读取本机 API Key · {error}"));
            LookupError::configuration("无法读取本机 API Key")
        })?
        .ok_or_else(|| LookupError::configuration("请先配置 SteamGridDB API Key"))?;
    let response = client()?
        .get(url)
        .bearer_auth(key)
        .send()
        .await
        .map_err(|error| {
            crate::logs::warn("covers", &format!("无法连接 SteamGridDB，请重试 · {error}"));
            LookupError::request("无法连接 SteamGridDB，请重试")
        })?;
    match response.status() {
        StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => {
            return Err(LookupError::configuration(
                "SteamGridDB API Key 无效，请重新配置",
            ));
        }
        StatusCode::NOT_FOUND => return Ok(Vec::new()),
        status if !status.is_success() => {
            return Err(LookupError::request("SteamGridDB 暂时无法完成查找，请重试"));
        }
        _ => {}
    }
    let body = read_body(response, 1024 * 1024).await?;
    let result: ApiResponse<T> = serde_json::from_slice(&body).map_err(|error| {
        crate::logs::warn("covers", &format!("无法解析 SteamGridDB 的查找结果 · {error}"));
        LookupError::request("无法解析 SteamGridDB 的查找结果")
    })?;
    if !result.success {
        return Err(LookupError::request("SteamGridDB 暂时无法完成查找，请重试"));
    }
    Ok(result.data.unwrap_or_default())
}

/// Searches SteamGridDB games by title.
pub async fn search_cover_games(title: String) -> Result<Vec<GameMatch>, LookupError> {
    let title = title.trim();
    if title.is_empty() {
        return Ok(Vec::new());
    }
    crate::logs::debug("covers", &format!("搜索 SteamGridDB · {title}"));
    let mut url = Url::parse(&format!("{API}/search/autocomplete")).expect("valid SteamGridDB URL");
    url.path_segments_mut()
        .expect("SteamGridDB base URL")
        .push(title);
    api_list(url).await
}

/// A Grid as the API returns it, before host and portrait checks.
#[derive(Deserialize)]
pub(crate) struct RawGrid {
    pub id: u32,
    pub url: String,
    pub thumb: String,
    pub width: u32,
    pub height: u32,
    pub score: i32,
}

fn allowed_image(url: &str) -> bool {
    Url::parse(url).is_ok_and(|url| allowed_image_url(&url))
}

/// Only HTTPS images on SteamGridDB's own hosts (and its S3 bucket) are downloaded.
fn allowed_image_url(url: &Url) -> bool {
    url.scheme() == "https"
        && url.port().is_none()
        && url.username().is_empty()
        && url.password().is_none()
        && url.host_str().is_some_and(|host| {
            host.ends_with(".steamgriddb.com")
                || (host == "s3.amazonaws.com" && url.path().starts_with("/steamgriddb/"))
        })
}

/// Keeps portrait covers on allowed hosts, puts 600x900 first, then by score, at most 6.
fn prepare_grids(grids: Vec<RawGrid>) -> Vec<Grid> {
    let mut grids: Vec<RawGrid> = grids
        .into_iter()
        .filter(|grid| {
            grid.width < grid.height && allowed_image(&grid.url) && allowed_image(&grid.thumb)
        })
        .collect();
    grids.sort_by_key(|grid| {
        (
            (grid.width, grid.height) != (600, 900),
            std::cmp::Reverse(grid.score),
        )
    });
    grids
        .into_iter()
        .take(6)
        .map(|grid| Grid {
            id: grid.id,
            url: grid.url,
            thumb: grid.thumb,
            width: grid.width,
            height: grid.height,
            score: grid.score,
        })
        .collect()
}

/// Portrait covers of a SteamGridDB game.
pub async fn cover_grids(game_id: u32) -> Result<Vec<Grid>, LookupError> {
    crate::logs::debug("covers", &format!("读取 SteamGridDB 封面 · game={game_id}"));
    let url = Url::parse_with_params(
        &format!("{API}/grids/game/{game_id}"),
        [
            ("types", "static"),
            ("mimes", "image/png,image/jpeg"),
            ("dimensions", "600x900,342x482,660x930"),
        ],
    )
    .expect("valid SteamGridDB URL");
    let grids: Vec<RawGrid> = api_list(url).await?;
    Ok(prepare_grids(grids))
}

async fn download_cover(url: Url) -> Result<CoverImage, LookupError> {
    if !allowed_image_url(&url) {
        return Err(LookupError::request("封面地址无效"));
    }
    let response = client()?
        .get(url)
        .send()
        .await
        .map_err(|error| {
            crate::logs::warn("covers", &format!("无法下载在线封面 · {error}"));
            LookupError::request("无法下载在线封面")
        })?;
    if !response.status().is_success() {
        return Err(LookupError::request("无法下载在线封面"));
    }
    let bytes = read_body(response, MAX_IMAGE).await?;
    blocking(move || CoverImage::from_bytes(bytes))
        .await
        .map_err(|error| {
            crate::logs::warn("covers", &format!("无法读取在线封面 · {error}"));
            LookupError::request("无法读取在线封面")
        })?
        .map_err(|error| {
            crate::logs::warn("covers", &format!("在线封面不是可用的 JPEG 或 PNG 图片 · {error}"));
            LookupError::request("在线封面不是可用的 JPEG 或 PNG 图片")
        })
}

/// Resolves the form's online or local cover choice into the edit saved to the library.
/// Returns the edit and whether an automatic recommendation failed to download.
pub async fn resolve_selection(
    online: Option<OnlineCover>,
    local: Option<CoverEdit>,
) -> Result<(Option<CoverEdit>, bool), GameSave> {
    let Some(OnlineCover { url, automatic }) = online else {
        return Ok((local, false));
    };
    let downloaded = match Url::parse(&url) {
        Ok(url) => download_cover(url).await,
        Err(_) => Err(LookupError::request("封面地址无效")),
    };
    match downloaded {
        Ok(image) => Ok((Some(CoverEdit::SetImage(image)), false)),
        Err(_) if automatic => Ok((local, true)),
        Err(error) => Err(GameSave::CoverDownloadFailed {
            message: error.message.to_owned(),
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn url(text: &str) -> Url {
        Url::parse(text).unwrap()
    }

    fn raw(id: u32, width: u32, height: u32, score: i32) -> RawGrid {
        RawGrid {
            id,
            url: format!("https://cdn2.steamgriddb.com/grid/{id}.png"),
            thumb: format!("https://cdn2.steamgriddb.com/thumb/{id}.png"),
            width,
            height,
            score,
        }
    }

    #[test]
    fn image_urls_must_be_https_on_steamgriddb_hosts() {
        assert!(allowed_image_url(&url(
            "https://cdn2.steamgriddb.com/grid/abc.png"
        )));
        assert!(!allowed_image_url(&url(
            "https://steamgriddb.com/grid/abc.png"
        )), "a bare host is not a subdomain");
        assert!(allowed_image_url(&url(
            "https://s3.amazonaws.com/steamgriddb/abc.png"
        )));
        assert!(!allowed_image_url(&url(
            "http://cdn2.steamgriddb.com/grid/abc.png"
        )));
        assert!(!allowed_image_url(&url(
            "https://cdn2.steamgriddb.com:8443/grid/abc.png"
        )));
        assert!(!allowed_image_url(&url(
            "https://user:pass@cdn2.steamgriddb.com/abc.png"
        )));
        assert!(!allowed_image_url(&url("https://example.com/abc.png")));
        assert!(!allowed_image_url(&url(
            "https://s3.amazonaws.com/other/abc.png"
        )));
    }

    #[test]
    fn grids_keep_portraits_sort_600x900_first_and_cap_at_six() {
        let mut inputs: Vec<RawGrid> = (0..8).map(|i| raw(i, 342, 482, i as i32)).collect();
        inputs.push(raw(100, 920, 430, 99));
        inputs.push(RawGrid {
            id: 101,
            url: "http://cdn2.steamgriddb.com/grid/http.png".into(),
            thumb: "https://cdn2.steamgriddb.com/thumb/http.png".into(),
            width: 600,
            height: 900,
            score: 99,
        });
        inputs.push(raw(102, 600, 900, 50));

        let grids = prepare_grids(inputs);
        assert_eq!(grids.len(), 6);
        assert_eq!(grids[0].id, 102, "600x900 first even with a lower score");
        assert_eq!(grids[1].id, 7, "then by score descending");
        assert_eq!(grids[2].id, 6);
        assert!(grids.iter().all(|grid| grid.id != 100 && grid.id != 101));
        assert_eq!(
            grids[0].url,
            "https://cdn2.steamgriddb.com/grid/102.png"
        );
        assert_eq!(
            grids[0].thumb,
            "https://cdn2.steamgriddb.com/thumb/102.png"
        );
    }

    #[test]
    fn api_keys_are_non_empty_printable_ascii_up_to_256_bytes() {
        assert!(valid_key("abc123"));
        assert!(!valid_key(""));
        assert!(!valid_key("   "));
        assert!(!valid_key("has space"));
        assert!(!valid_key("换行\n"));
        assert!(!valid_key(&"a".repeat(257)));
        assert!(valid_key(&"a".repeat(256)));
    }
}
