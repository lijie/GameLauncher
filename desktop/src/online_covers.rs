use game_launcher::{CoverEdit, CoverImage, Game};
use reqwest::{Client, Response, StatusCode, Url};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::io;
use std::ptr::{null, null_mut};
use std::sync::OnceLock;
use std::time::Duration;
use windows_sys::Win32::Foundation::ERROR_NOT_FOUND;
use windows_sys::Win32::Security::Credentials::{
    CRED_PERSIST_LOCAL_MACHINE, CRED_TYPE_GENERIC, CREDENTIALW, CredDeleteW, CredFree, CredReadW,
    CredWriteW,
};
use windows_sys::Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL};

const API: &str = "https://www.steamgriddb.com/api/v2";
const MAX_IMAGE: usize = 8 * 1024 * 1024;

#[derive(Serialize)]
pub(crate) struct LookupError {
    kind: &'static str,
    message: &'static str,
}

impl LookupError {
    fn request(message: &'static str) -> Self {
        Self {
            kind: "request",
            message,
        }
    }

    fn configuration(message: &'static str) -> Self {
        Self {
            kind: "configuration",
            message,
        }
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
    let mut credential = null_mut();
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

#[tauri::command]
pub(crate) fn cover_configured() -> Result<bool, String> {
    api_key()
        .map(|key| key.is_some())
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub(crate) fn configure_cover_key(key: Option<String>) -> Result<(), String> {
    let mut name = credential_name();
    if let Some(key) = key.as_deref() {
        let mut bytes = key.trim().as_bytes().to_vec();
        if bytes.is_empty() || bytes.len() > 256 || !bytes.iter().all(u8::is_ascii_graphic) {
            return Err("请输入有效的 SteamGridDB API Key".into());
        }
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

#[tauri::command]
pub(crate) fn open_cover_key_page() -> Result<(), String> {
    open_fixed_page("https://www.steamgriddb.com/profile/preferences/api")
        .map_err(|_| {
            log::warn!(target: "covers", "无法打开 SteamGridDB API 设置页");
            "无法打开 SteamGridDB API 设置页".to_owned()
        })
}

/// Open a fixed, compiled-in web page in the default browser.
pub(crate) fn open_fixed_page(url: &'static str) -> Result<(), ()> {
    let url: Vec<_> = url.encode_utf16().chain([0]).collect();
    // The URL buffer stays valid for the call.
    let result = unsafe {
        ShellExecuteW(
            null_mut(),
            null(),
            url.as_ptr(),
            null(),
            null(),
            SW_SHOWNORMAL,
        )
    };
    if result as isize <= 32 {
        return Err(());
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
            log::warn!(target: "covers", "无法初始化在线封面连接 · {error}");
            LookupError::request("无法初始化在线封面连接")
        })
}

async fn read_body(mut response: Response, limit: usize) -> Result<Vec<u8>, LookupError> {
    let mut body = Vec::new();
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|error| {
            log::warn!(target: "covers", "无法读取 SteamGridDB 响应 · {error}");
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
            log::warn!(target: "covers", "无法读取本机 API Key · {error}");
            LookupError::configuration("无法读取本机 API Key")
        })?
        .ok_or_else(|| LookupError::configuration("请先配置 SteamGridDB API Key"))?;
    let response = client()?
        .get(url)
        .bearer_auth(key)
        .send()
        .await
        .map_err(|error| {
            log::warn!(target: "covers", "无法连接 SteamGridDB，请重试 · {error}");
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
    let result: ApiResponse<T> = serde_json::from_slice(&body)
        .map_err(|error| {
            log::warn!(target: "covers", "无法解析 SteamGridDB 的查找结果 · {error}");
            LookupError::request("无法解析 SteamGridDB 的查找结果")
        })?;
    if !result.success {
        return Err(LookupError::request("SteamGridDB 暂时无法完成查找，请重试"));
    }
    Ok(result.data.unwrap_or_default())
}

#[derive(Deserialize, Serialize)]
pub(crate) struct GameMatch {
    id: u32,
    name: String,
    release_date: Option<i64>,
}

#[tauri::command]
pub(crate) async fn search_cover_games(title: String) -> Result<Vec<GameMatch>, LookupError> {
    let title = title.trim();
    if title.is_empty() {
        return Ok(Vec::new());
    }
    let mut url = Url::parse(&format!("{API}/search/autocomplete")).expect("valid SteamGridDB URL");
    url.path_segments_mut()
        .expect("SteamGridDB base URL")
        .push(title);
    api_list(url).await
}

#[derive(Deserialize, Serialize)]
pub(crate) struct Grid {
    id: u32,
    url: Url,
    thumb: Url,
    width: u32,
    height: u32,
    score: i32,
}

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

#[tauri::command]
pub(crate) async fn cover_grids(game_id: u32) -> Result<Vec<Grid>, LookupError> {
    let url = Url::parse_with_params(
        &format!("{API}/grids/game/{game_id}"),
        [
            ("types", "static"),
            ("mimes", "image/png,image/jpeg"),
            ("dimensions", "600x900,342x482,660x930"),
        ],
    )
    .expect("valid SteamGridDB URL");
    let mut grids: Vec<Grid> = api_list(url).await?;
    grids.retain(|grid| {
        grid.width < grid.height && allowed_image_url(&grid.url) && allowed_image_url(&grid.thumb)
    });
    grids.sort_by_key(|grid| {
        (
            (grid.width, grid.height) != (600, 900),
            std::cmp::Reverse(grid.score),
        )
    });
    grids.truncate(6);
    Ok(grids)
}

#[derive(Deserialize)]
pub(crate) struct OnlineCover {
    url: Url,
    automatic: bool,
}

#[derive(Serialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub(crate) enum GameSave {
    Saved { game: Game, cover_warning: bool },
    CoverDownloadFailed { message: &'static str },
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
            log::warn!(target: "covers", "无法下载在线封面 · {error}");
            LookupError::request("无法下载在线封面")
        })?;
    if !response.status().is_success() {
        return Err(LookupError::request("无法下载在线封面"));
    }
    let bytes = read_body(response, MAX_IMAGE).await?;
    tauri::async_runtime::spawn_blocking(move || CoverImage::from_bytes(bytes))
        .await
        .map_err(|error| {
            log::warn!(target: "covers", "无法读取在线封面 · {error}");
            LookupError::request("无法读取在线封面")
        })?
        .map_err(|error| {
            log::warn!(target: "covers", "在线封面不是可用的 JPEG 或 PNG 图片 · {error}");
            LookupError::request("在线封面不是可用的 JPEG 或 PNG 图片")
        })
}

pub(crate) async fn resolve_selection(
    online: Option<OnlineCover>,
    local: Option<CoverEdit>,
) -> Result<(Option<CoverEdit>, bool), GameSave> {
    let Some(OnlineCover { url, automatic }) = online else {
        return Ok((local, false));
    };
    match download_cover(url).await {
        Ok(image) => Ok((Some(CoverEdit::SetImage(image)), false)),
        Err(_) if automatic => Ok((local, true)),
        Err(error) => Err(GameSave::CoverDownloadFailed {
            message: error.message,
        }),
    }
}
