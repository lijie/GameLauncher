use anyhow::{Context, Result, bail, ensure};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use reqwest::{Url, blocking::Client};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::path::Path;
use std::ptr::{null, null_mut};
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::LocalFree;
use windows_sys::Win32::Security::Cryptography::{
    CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData,
};
use windows_sys::Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL};

const SCOPE: &str = "https://www.googleapis.com/auth/drive.file";
const TOKEN_URL: &str = "https://oauth2.googleapis.com/token";
const CREDENTIALS: &str = "google-drive-token.bin";

#[derive(Deserialize)]
struct ClientFile {
    installed: DesktopClient,
}

#[derive(Deserialize)]
struct DesktopClient {
    client_id: String,
    client_secret: String,
}

#[derive(Deserialize)]
struct Token {
    access_token: String,
    refresh_token: Option<String>,
    scope: Option<String>,
}

#[derive(Deserialize, Serialize)]
struct StoredToken {
    client_id: String,
    refresh_token: String,
}

impl DesktopClient {
    fn load(directory: &Path) -> Result<Self> {
        let file = directory.join("google-oauth-client.json");
        let config: ClientFile =
            serde_json::from_slice(&fs::read(&file).with_context(|| {
                format!("请配置 Google 桌面应用 OAuth 文件 {}", file.display())
            })?)
            .context("无法读取 Google 桌面应用 OAuth 配置")?;
        Ok(config.installed)
    }

    fn exchange(&self, client: &Client, grant: &[(&str, &str)]) -> Result<Token> {
        let params = [
            grant,
            &[
                ("client_id", &self.client_id),
                ("client_secret", &self.client_secret),
            ],
        ]
        .concat();
        let response = client
            .post(TOKEN_URL)
            .form(&params)
            .send()
            .context("无法连接 Google 授权服务")?;
        let status = response.status();
        if !status.is_success() {
            #[derive(Deserialize)]
            struct OAuthError {
                error: String,
            }
            if response
                .json::<OAuthError>()
                .is_ok_and(|error| error.error == "invalid_grant")
            {
                bail!("Google Drive 授权已失效，请重新登录");
            }
            bail!("Google 授权失败（HTTP {status}）");
        }
        let token: Token = response.json().context("无法读取 Google 授权结果")?;
        if let Some(scope) = &token.scope {
            ensure!(
                scope.split_whitespace().any(|value| value == SCOPE),
                "请允许启动器访问 Google Drive 文件"
            );
        }
        Ok(token)
    }

    fn store_refresh_token(&self, directory: &Path, token: String) -> Result<()> {
        let token = StoredToken {
            client_id: self.client_id.clone(),
            refresh_token: token,
        };
        let encrypted = transform_token(&serde_json::to_vec(&token)?, TokenProtection::Encrypt)?;
        let mut file = tempfile::NamedTempFile::new_in(directory)?;
        file.write_all(&encrypted)?;
        file.as_file().sync_all()?;
        file.persist(directory.join(CREDENTIALS))
            .context("无法保存 Google Drive 授权")?;
        Ok(())
    }
}

pub(super) fn authorize(directory: &Path, client: &Client) -> Result<()> {
    let config = DesktopClient::load(directory)?;
    let state = random_key()?;
    let verifier = random_key()?;
    let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
    let listener = TcpListener::bind(("127.0.0.1", 0)).context("无法启动 Google 登录回调")?;
    listener.set_nonblocking(true)?;
    let redirect = Url::parse(&format!("http://{}/", listener.local_addr()?))?;
    let mut authorization = Url::parse("https://accounts.google.com/o/oauth2/v2/auth")?;
    authorization.query_pairs_mut().extend_pairs([
        ("client_id", config.client_id.as_str()),
        ("redirect_uri", redirect.as_str()),
        ("response_type", "code"),
        ("scope", SCOPE),
        ("code_challenge", &challenge),
        ("code_challenge_method", "S256"),
        ("state", &state),
        ("access_type", "offline"),
        ("prompt", "select_account consent"),
    ]);
    open_browser(&authorization)?;
    let code = receive_code(listener, &redirect, &state)?;
    let token = config.exchange(
        client,
        &[
            ("grant_type", "authorization_code"),
            ("code", &code),
            ("code_verifier", &verifier),
            ("redirect_uri", redirect.as_str()),
        ],
    )?;
    config.store_refresh_token(
        directory,
        token
            .refresh_token
            .context("Google 未返回离线授权，请重新登录")?,
    )
}

pub(super) fn access_token(directory: &Path, client: &Client) -> Result<String> {
    let config = DesktopClient::load(directory)?;
    let encrypted = fs::read(directory.join(CREDENTIALS)).context("请先登录 Google Drive")?;
    let saved: StoredToken =
        serde_json::from_slice(&transform_token(&encrypted, TokenProtection::Decrypt)?)
            .context("无法读取 Google Drive 授权，请重新登录")?;
    ensure!(
        saved.client_id == config.client_id,
        "Google OAuth 客户端已更改，请重新登录"
    );
    let refreshed = config.exchange(
        client,
        &[
            ("grant_type", "refresh_token"),
            ("refresh_token", &saved.refresh_token),
        ],
    )?;
    if let Some(token) = refreshed.refresh_token {
        config.store_refresh_token(directory, token)?;
    }
    Ok(refreshed.access_token)
}

fn random_key() -> Result<String> {
    let mut bytes = [0; 32];
    getrandom::fill(&mut bytes)
        .map_err(|error| anyhow::anyhow!("无法生成 Google 授权密钥：{error}"))?;
    Ok(URL_SAFE_NO_PAD.encode(bytes))
}

fn receive_code(listener: TcpListener, redirect: &Url, state: &str) -> Result<String> {
    let deadline = Instant::now() + Duration::from_secs(180);
    while Instant::now() < deadline {
        let (mut stream, _) = match listener.accept() {
            Ok(connection) => connection,
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(50));
                continue;
            }
            Err(error) => return Err(error.into()),
        };
        stream.set_nonblocking(false)?;
        let timeout = Some(Duration::from_secs(2));
        stream.set_read_timeout(timeout)?;
        stream.set_write_timeout(timeout)?;
        let mut line = String::new();
        let request = BufReader::new(&stream).take(8192).read_line(&mut line);
        let mut parts = line.split_whitespace();
        let target = match (request, parts.next(), parts.next()) {
            (Ok(_), Some("GET"), Some(target)) if target.starts_with("/?") => {
                redirect.join(target).ok()
            }
            _ => None,
        };
        if let Some(target) = target {
            let mut pairs = target.query_pairs();
            if pairs.any(|(key, value)| key == "state" && value == state) {
                let code = target.query_pairs().find(|(key, _)| key == "code");
                let message = if code.is_some() {
                    "已收到 Google 登录响应。请返回游戏启动器。"
                } else {
                    "Google 登录未完成。请返回游戏启动器重试。"
                };
                let _ = write!(
                    stream,
                    "HTTP/1.1 200 OK\r\nContent-Type: text/plain; charset=utf-8\r\nCache-Control: no-store\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{message}",
                    message.len()
                );
                return code
                    .map(|(_, value)| value.into_owned())
                    .context("Google 登录已取消或未授权");
            }
        }
        let _ = stream.write_all(
            b"HTTP/1.1 400 Bad Request\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
        );
    }
    bail!("Google 登录超时，请重试");
}

fn open_browser(url: &Url) -> Result<()> {
    let target: Vec<u16> = url.as_str().encode_utf16().chain([0]).collect();
    // The target is the authorization URL built above, passed directly to the system URL handler.
    let result = unsafe {
        ShellExecuteW(
            null_mut(),
            null(),
            target.as_ptr(),
            null(),
            null(),
            SW_SHOWNORMAL,
        )
    };
    ensure!(result as isize > 32, "无法打开默认浏览器");
    Ok(())
}

enum TokenProtection {
    Encrypt,
    Decrypt,
}

fn transform_token(bytes: &[u8], operation: TokenProtection) -> Result<Vec<u8>> {
    let input = CRYPT_INTEGER_BLOB {
        cbData: bytes.len().try_into()?,
        pbData: bytes.as_ptr().cast_mut(),
    };
    let mut output = CRYPT_INTEGER_BLOB::default();
    // DPAPI allocates the output with LocalAlloc and protects it for this Windows user.
    unsafe {
        let success = if matches!(operation, TokenProtection::Encrypt) {
            CryptProtectData(
                &input,
                null(),
                null(),
                null(),
                null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
        } else {
            CryptUnprotectData(
                &input,
                null_mut(),
                null(),
                null(),
                null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
        };
        if success == 0 {
            return Err(io::Error::last_os_error())
                .context("无法处理本机 Google Drive 授权，请重新登录");
        }
        let result = if output.cbData == 0 {
            Vec::new()
        } else {
            std::slice::from_raw_parts(output.pbData, output.cbData as usize).to_vec()
        };
        LocalFree(output.pbData.cast());
        Ok(result)
    }
}
