mod oauth;
#[cfg(test)]
mod tests;

use crate::{DriveSync, Library};
use anyhow::{Context, Result, bail, ensure};
use reqwest::{
    StatusCode, Url,
    blocking::{Client, Response},
    redirect::Policy,
};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::json;
use std::fs::{self, File, OpenOptions};
use std::path::Path;
use std::time::Duration;

const FOLDER_TYPE: &str = "application/vnd.google-apps.folder";
const ROOT_NAME: &str = "GameLauncher Saves";
const ROOT_FILTER: &str = "appProperties has { key='gameLauncher' and value='saves' }";

#[derive(Deserialize, Serialize)]
pub struct DriveFolder {
    pub id: String,
    pub name: String,
}

pub fn authorize_drive(directory: &Path) -> Result<()> {
    let _operation = lock_drive_operation(directory)?;
    oauth::authorize(directory, &http_client()?)
}

pub fn list_save_folders(directory: &Path) -> Result<Vec<DriveFolder>> {
    let _operation = lock_drive_operation(directory)?;
    DriveClient::connect(directory)?.save_folders()
}

pub fn create_save_folder(directory: &Path, game: i64) -> Result<DriveSync> {
    create_save_folder_with(directory, game, || DriveClient::connect(directory))
}

fn create_save_folder_with(
    directory: &Path,
    game: i64,
    connect: impl FnOnce() -> Result<DriveClient>,
) -> Result<DriveSync> {
    let library = Library::open(directory)?;
    if let linked @ DriveSync::Linked { .. } = library.enable_drive_sync(game)? {
        return Ok(linked);
    }
    let _operation = lock_drive_operation(directory)?;
    let details = library.game_details(game)?;
    if let linked @ DriveSync::Linked { .. } = details.drive_sync {
        return Ok(linked);
    }

    let drive = connect()?;
    let account = drive.account_id()?;
    let parent = get_or_create_root(&drive, &library, &account)?;
    let id = match library.pending_drive_folder(game, &account)? {
        Some(id) => id,
        None => {
            let id = drive.generate_id()?;
            // Persist the ID before sending a request that might succeed even if its response is lost.
            library.reserve_drive_folder(game, &account, &id)?;
            id
        }
    };
    ensure!(
        matches!(
            drive.create_folder(&id, &details.title, &parent, false)?,
            FolderState::Active
        ),
        "Google Drive 文件夹已移至垃圾箱"
    );
    library.bind_drive_folder(game, id)
}

pub fn link_save_folder(directory: &Path, game: i64, folder: &str) -> Result<DriveSync> {
    link_save_folder_with(directory, game, folder, || DriveClient::connect(directory))
}

fn link_save_folder_with(
    directory: &Path,
    game: i64,
    folder: &str,
    connect: impl FnOnce() -> Result<DriveClient>,
) -> Result<DriveSync> {
    let library = Library::open(directory)?;
    let _operation = lock_drive_operation(directory)?;
    let sync = library.enable_drive_sync(game)?;
    if let DriveSync::Linked { folder_id } = &sync {
        ensure!(folder_id == folder, "此游戏已关联云端存档目录");
        return Ok(sync);
    }
    let drive = connect()?;
    ensure!(
        drive
            .save_folders()?
            .iter()
            .any(|candidate| candidate.id == folder),
        "所选云端存档目录不可用，请刷新列表后重选"
    );
    library.bind_drive_folder(game, folder.to_owned())
}

fn get_or_create_root(drive: &DriveClient, library: &Library, account: &str) -> Result<String> {
    // The private marker keeps the dedicated folder discoverable after it moves.
    if let Some(root) = drive
        .folders_matching(ROOT_FILTER)?
        .into_iter()
        .min_by(|a, b| a.id.cmp(&b.id))
    {
        return Ok(root.id);
    }

    if let Some(id) = library.reserved_drive_root(account)?
        && matches!(
            drive.create_folder(&id, ROOT_NAME, "root", true)?,
            FolderState::Active
        )
    {
        return Ok(id);
    }

    let id = drive.generate_id()?;
    library.reserve_drive_root(account, &id)?;
    ensure!(
        matches!(
            drive.create_folder(&id, ROOT_NAME, "root", true)?,
            FolderState::Active
        ),
        "Google Drive 云端存档专用目录已移至垃圾箱"
    );
    Ok(id)
}

fn lock_drive_operation(directory: &Path) -> Result<File> {
    fs::create_dir_all(directory)?;
    let lock = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(directory.join("drive-operation.lock"))?;
    lock.try_lock()
        .context("正在执行另一项 Google Drive 操作，请稍后重试")?;
    Ok(lock)
}

fn http_client() -> Result<Client> {
    Ok(Client::builder()
        .timeout(Duration::from_secs(15))
        .redirect(Policy::none())
        .build()?)
}

enum FolderState {
    Active,
    Trashed,
}

struct DriveClient {
    http: Client,
    base: Url,
    access_token: String,
}

impl DriveClient {
    fn connect(directory: &Path) -> Result<Self> {
        let http = http_client()?;
        let access_token = oauth::access_token(directory, &http)?;
        Ok(Self {
            http,
            base: Url::parse("https://www.googleapis.com/drive/v3/")?,
            access_token,
        })
    }

    fn get(&self, path: &str, query: &[(&str, &str)]) -> Result<Response> {
        self.http
            .get(self.base.join(path)?)
            .bearer_auth(&self.access_token)
            .query(query)
            .send()
            .context("无法连接 Google Drive")
    }

    fn account_id(&self) -> Result<String> {
        #[derive(Deserialize)]
        struct About {
            user: User,
        }
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct User {
            permission_id: String,
        }
        let about: About = drive_json(self.get("about", &[("fields", "user(permissionId)")])?)?;
        Ok(about.user.permission_id)
    }

    fn folders_matching(&self, filter: &str) -> Result<Vec<DriveFolder>> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct FolderPage {
            #[serde(default)]
            files: Vec<DriveFolder>,
            next_page_token: Option<String>,
        }

        let query = format!("trashed = false and mimeType = '{FOLDER_TYPE}' and {filter}");
        let mut folders = Vec::new();
        let mut page_token: Option<String> = None;
        loop {
            let mut params = vec![
                ("q", query.as_str()),
                ("fields", "nextPageToken,files(id,name)"),
            ];
            if let Some(token) = &page_token {
                params.push(("pageToken", token));
            }
            let page: FolderPage = drive_json(self.get("files", &params)?)?;
            folders.extend(page.files);
            page_token = page.next_page_token;
            if page_token.is_none() {
                return Ok(folders);
            }
        }
    }

    fn save_folders(&self) -> Result<Vec<DriveFolder>> {
        let mut folders = Vec::new();
        for root in self.folders_matching(ROOT_FILTER)? {
            let parent = root.id.replace('\\', "\\\\").replace('\'', "\\'");
            folders.extend(self.folders_matching(&format!("'{parent}' in parents"))?);
        }
        folders.sort_unstable_by(|a, b| (&a.name, &a.id).cmp(&(&b.name, &b.id)));
        Ok(folders)
    }

    fn generate_id(&self) -> Result<String> {
        #[derive(Deserialize)]
        struct Ids {
            ids: Vec<String>,
        }
        let ids: Ids =
            drive_json(self.get("files/generateIds", &[("count", "1"), ("space", "drive")])?)?;
        ids.ids
            .into_iter()
            .next()
            .context("Google Drive 未返回文件夹 ID")
    }

    fn create_folder(&self, id: &str, name: &str, parent: &str, root: bool) -> Result<FolderState> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct DriveFile {
            id: String,
            mime_type: String,
            trashed: bool,
        }
        const FIELDS: &str = "id,mimeType,trashed";
        let mut folder =
            json!({"id": id, "name": name, "mimeType": FOLDER_TYPE, "parents": [parent]});
        if root {
            folder["appProperties"] = json!({"gameLauncher": "saves"});
        }
        let response = self
            .http
            .post(self.base.join("files")?)
            .bearer_auth(&self.access_token)
            .query(&[("fields", FIELDS)])
            .json(&folder)
            .send()
            .context("无法在 Google Drive 创建文件夹")?;
        let file: DriveFile = if response.status() == StatusCode::CONFLICT {
            let mut url = self.base.join("files")?;
            url.path_segments_mut()
                .expect("Drive API has a hierarchical URL")
                .push(id);
            drive_json(
                self.http
                    .get(url)
                    .bearer_auth(&self.access_token)
                    .query(&[("fields", FIELDS)])
                    .send()
                    .context("无法读取 Google Drive 文件夹")?,
            )?
        } else {
            drive_json(response)?
        };
        ensure!(
            file.id == id && file.mime_type == FOLDER_TYPE,
            "Google Drive 文件夹不可用"
        );
        Ok(if file.trashed {
            FolderState::Trashed
        } else {
            FolderState::Active
        })
    }
}

fn drive_json<T: DeserializeOwned>(response: Response) -> Result<T> {
    let status = response.status();
    if status == StatusCode::UNAUTHORIZED {
        bail!("Google Drive 授权已失效，请重新登录");
    }
    ensure!(
        status.is_success(),
        "Google Drive 操作失败（HTTP {status}）"
    );
    response.json().context("无法读取 Google Drive 响应")
}
