use super::*;
use crate::{GameEdit, Installation};
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::thread;

#[derive(Default)]
struct RemoteDrive {
    next_id: usize,
    files: Vec<Value>,
    lose_game_create_response: bool,
}

impl RemoteDrive {
    fn respond(&mut self, method: &str, url: &Url, body: &str) -> (&'static str, Value) {
        let query: std::collections::HashMap<_, _> = url.query_pairs().collect();
        match (method, url.path()) {
            ("GET", "/about") => ("200 OK", json!({"user": {"permissionId": "same-account"}})),
            ("GET", "/files/generateIds") => {
                self.next_id += 1;
                (
                    "200 OK",
                    json!({"ids": [format!("folder-{}", self.next_id)]}),
                )
            }
            ("GET", "/files") => {
                let q = &query["q"];
                let parent = q
                    .split_once(" in parents")
                    .map(|(prefix, _)| prefix.rsplit('\'').nth(1).unwrap());
                let files: Vec<_> = self
                    .files
                    .iter()
                    .filter(|file| {
                        file["trashed"] == false
                            && parent.is_none_or(|parent| file["parents"][0] == parent)
                            && (!q.contains("appProperties")
                                || file["appProperties"]["gameLauncher"] == "saves")
                    })
                    .collect();
                let index = query
                    .get("pageToken")
                    .map_or(0, |value| value.parse().unwrap());
                let next = (index + 1 < files.len()).then(|| (index + 1).to_string());
                let mut page =
                    json!({"files": files.iter().skip(index).take(1).collect::<Vec<_>>()});
                if let Some(next) = next {
                    page["nextPageToken"] = json!(next);
                }
                ("200 OK", page)
            }
            ("POST", "/files") => {
                let mut file: Value = serde_json::from_str(body).unwrap();
                if self
                    .files
                    .iter()
                    .any(|existing| existing["id"] == file["id"])
                {
                    return ("409 Conflict", json!({}));
                }
                file["trashed"] = json!(false);
                self.files.push(file.clone());
                if file["parents"][0] != "root"
                    && std::mem::take(&mut self.lose_game_create_response)
                {
                    return ("503 Service Unavailable", json!({}));
                }
                ("200 OK", file)
            }
            ("GET", file) if file.starts_with("/files/") => self
                .files
                .iter()
                .find(|entry| entry["id"] == file.trim_start_matches("/files/"))
                .map_or(("404 Not Found", json!({})), |file| {
                    ("200 OK", file.clone())
                }),
            _ => panic!("unexpected Drive request: {method} {url}"),
        }
    }
}

fn serve(listener: TcpListener, drive: Arc<Mutex<RemoteDrive>>) {
    for stream in listener.incoming() {
        let mut stream = stream.unwrap();
        let mut request = BufReader::new(&stream);
        let mut line = String::new();
        if request.read_line(&mut line).unwrap() == 0 {
            break;
        }
        let mut parts = line.split_whitespace();
        let method = parts.next().unwrap();
        let url = Url::parse("http://localhost")
            .unwrap()
            .join(parts.next().unwrap())
            .unwrap();
        let mut length = 0;
        loop {
            let mut header = String::new();
            request.read_line(&mut header).unwrap();
            let Some((name, value)) = header.split_once(':') else {
                break;
            };
            if name.eq_ignore_ascii_case("content-length") {
                length = value.trim().parse().unwrap();
            }
        }
        let mut body = vec![0; length];
        request.read_exact(&mut body).unwrap();
        let (status, response) =
            drive
                .lock()
                .unwrap()
                .respond(method, &url, &String::from_utf8(body).unwrap());
        let response = response.to_string();
        write!(stream, "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{response}", response.len()).unwrap();
    }
}

#[test]
fn two_installations_can_select_the_same_drive_folder_across_renames_and_retries() -> Result<()> {
    let computer_a = tempfile::tempdir()?;
    let computer_b = tempfile::tempdir()?;
    let add_game = |directory: &Path, title: &str, save_directory: PathBuf| {
        Library::open(directory)?.add(
            title.into(),
            Installation {
                executable: "game.exe".into(),
                args: Vec::new(),
                working_directory: None,
                save_directory: Some(save_directory),
            },
            None,
        )
    };
    let saves_a = computer_a.path().join("Saves on A");
    let saves_b = computer_b.path().join("Saves on B");
    let a = add_game(computer_a.path(), "共同游戏", saves_a.clone())?.id;
    add_game(
        computer_b.path(),
        "Other game",
        computer_b.path().join("Other saves"),
    )?;
    let b = add_game(computer_b.path(), "Local name on B", saves_b.clone())?.id;
    assert_ne!(a, b);

    let listener = TcpListener::bind(("127.0.0.1", 0))?;
    let address = listener.local_addr()?;
    let remote = Arc::new(Mutex::new(RemoteDrive {
        lose_game_create_response: true,
        ..RemoteDrive::default()
    }));
    let server = Arc::clone(&remote);
    let worker = thread::spawn(move || serve(listener, server));
    let connect = || {
        Ok(DriveClient {
            http: Client::builder().no_proxy().build()?,
            base: Url::parse(&format!("http://{address}/"))?,
            access_token: "fixture".into(),
        })
    };

    let create = || create_save_folder_with(computer_a.path(), a, connect);
    assert!(create().is_err());
    assert_eq!(
        Library::open(computer_a.path())?
            .game_details(a)?
            .drive_sync,
        DriveSync::Pending
    );
    let linked = DriveSync::Linked {
        folder_id: "folder-2".into(),
    };
    assert_eq!(create()?, linked);
    {
        let mut drive = remote.lock().unwrap();
        assert_eq!(drive.files.len(), 2);
        assert_eq!(drive.files[0]["name"], "GameLauncher Saves");
        assert_eq!(drive.files[1]["name"], "共同游戏");
        drive.files[0]["name"] = json!("Renamed launcher folder");
        drive.files[0]["parents"] = json!(["work-folder"]);
        drive.files[1]["name"] = json!("Duplicate name");
        let mut duplicate = drive.files[1].clone();
        duplicate["id"] = json!("other-folder");
        drive.files.push(duplicate);
    }

    let drive = connect()?;
    let choices = drive.save_folders()?;
    assert_eq!(
        choices
            .iter()
            .map(|folder| (folder.name.as_str(), folder.id.as_str()))
            .collect::<Vec<_>>(),
        [
            ("Duplicate name", "folder-2"),
            ("Duplicate name", "other-folder")
        ]
    );
    let bind = |folder| link_save_folder_with(computer_b.path(), b, folder, connect);
    assert!(bind("folder-1").is_err());
    assert_eq!(bind(&choices[0].id)?, linked);

    Library::open(computer_a.path())?.edit(
        a,
        GameEdit {
            title: Some("Renamed game entry".into()),
            executable: None,
            args: None,
            working_directory: None,
            save_directory: None,
            cover: None,
        },
    )?;
    assert!(bind("other-folder").is_err());
    assert_eq!(
        create_save_folder_with(computer_a.path(), a, || panic!("already linked"))?,
        linked
    );
    for (computer, id, saves) in [(&computer_a, a, saves_a), (&computer_b, b, saves_b)] {
        let details = Library::open(computer.path())?.game_details(id)?;
        assert_eq!(details.drive_sync, linked);
        assert_eq!(details.installation.save_directory, Some(saves));
    }

    remote.lock().unwrap().files[0]["trashed"] = json!(true);
    let new_game = add_game(
        computer_a.path(),
        "Another game",
        computer_a.path().join("New saves"),
    )?
    .id;
    assert_eq!(
        create_save_folder_with(computer_a.path(), new_game, connect)?,
        DriveSync::Linked {
            folder_id: "folder-4".into()
        },
    );
    assert_eq!(drive.save_folders()?[0].name, "Another game");
    assert_eq!(
        Library::open(computer_a.path())?
            .game_details(a)?
            .drive_sync,
        linked
    );

    std::net::TcpStream::connect(address)?;
    worker.join().unwrap();
    Ok(())
}
