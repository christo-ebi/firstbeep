//! What can be done with recordings: start, stop, name, copy, bring in, delete.
//!
//! Only the recorder writes to the present session. The rest are files that
//! nobody else uses.

use std::io;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

use axum::Router;
use axum::body::{Body, Bytes};
use axum::extract::{ConnectInfo, DefaultBodyLimit, Path as Part, Query, State};
use axum::http::{HeaderMap, HeaderName, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use firstbeep_link::folder::{self, IMPORTED, name_of, stem_of};
use firstbeep_link::protocol::Request;
use firstbeep_link::{Reader, Writer, record};
use futures_util::{StreamExt, stream};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

use crate::answers::{Answer, Problem, blocking, check_may_manage_recordings, failed, refused};
use crate::hub::Hub;
use crate::sessions::{self, TITLE};
use crate::web::{Shared, is_here};

/// Space on the disk that an import must leave for recording.
const RESERVE: u64 = 1024 * 1024 * 1024;
/// Begins the names of files that are only needed for a moment.
const SCRATCH: &str = ".firstbeep-tmp-";
/// The tables that `firstbeep export` writes.
const TABLES: [&str; 4] = ["values.csv", "events.csv", "commands.csv", "tests.csv"];
/// A report shows texts that anyone can have sent. Nothing in it may run or load.
const REPORT_POLICY: &str =
    "default-src 'none'; style-src 'unsafe-inline'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'";

pub fn routes() -> Router<Shared> {
    Router::new()
        .route("/recordings.txt", get(list))
        .route("/recordings/start", post(start))
        .route("/recordings/stop", post(stop))
        .route("/recordings/folder", post(change_folder))
        .route("/recordings/import", post(import))
        .route("/recordings/{name}", get(download).delete(remove))
        .route("/recordings/{name}/title", post(rename))
        .route("/recordings/{name}/report.html", get(show_report))
        .route("/recordings/{name}/{table}", get(download_table))
        // An import is read bit by bit, and nothing else is large.
        .layer(DefaultBodyLimit::max(64 * 1024))
        .route_layer(axum::middleware::from_fn(no_store))
}

/// Lists and files change, so a browser must not keep them.
async fn no_store(request: axum::extract::Request, next: axum::middleware::Next) -> Response {
    let mut response = next.run(request).await;
    response.headers_mut().insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    response.headers_mut().insert(header::X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
    response
}

fn find(hub: &Hub, name: &str) -> Answer<PathBuf> {
    let missing = || Problem(StatusCode::NOT_FOUND, "This recording is no longer there".into());
    sessions::find(&hub.folder(), name).ok_or_else(missing)
}

/// First how things are, as names and values, then an empty line and the
/// recordings. Tabs are between all of them.
async fn list(
    State(shared): State<Shared>,
    ConnectInfo(from): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
) -> Answer<String> {
    let is_near = is_here(from, &headers);
    let can_change = check_may_manage_recordings(&shared, from, &headers).is_ok();
    blocking(move || {
        let hub = &shared.hub;
        let (folder, state) = (hub.folder(), hub.state());
        let recording = match (state.has_recorder, state.is_stopped, state.is_recording) {
            (false, ..) => "none",
            (_, true, _) => "stopped",
            (.., true) => "recording",
            _ => "failing",
        };
        let chosen = folder::chosen(&hub.usual);
        let missing = if chosen == folder { String::new() } else { chosen.display().to_string() };
        let facts = [
            ("folder", folder.display().to_string()),
            ("usual", hub.usual.display().to_string()),
            ("missing", missing),
            ("free", free_space(&folder).unwrap_or_default().to_string()),
            ("present", hub.present().as_deref().map(name_of).unwrap_or_default()),
            ("state", recording.into()),
            ("can-change", u8::from(can_change).to_string()),
            ("can-move", u8::from(can_change && is_near).to_string()),
        ];
        let facts: String = facts.iter().map(|(name, value)| format!("{name}\t{value}\n")).collect();
        Ok(format!("{facts}\n{}", sessions::as_text(&sessions::list(&folder))))
    })
    .await
}

fn free_space(folder: &Path) -> io::Result<u64> {
    let disk = nix::sys::statvfs::statvfs(folder)?;
    Ok(disk.blocks_available().saturating_mul(disk.fragment_size()))
}

/// The body can hold a name for the new recording.
async fn start(
    State(shared): State<Shared>,
    ConnectInfo(from): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    title: String,
) -> Answer {
    check_may_manage_recordings(&shared, from, &headers)?;
    let start = |tag| Request::StartNew { tag, folder: String::new() };
    shared.hub.ask_recorder(start).await.map_err(refused)?;
    let title = sessions::one_line(&title);
    if !title.is_empty() {
        shared.hub.keep(TITLE, title.into_bytes());
    }
    Ok(StatusCode::NO_CONTENT)
}

async fn stop(State(shared): State<Shared>, ConnectInfo(from): ConnectInfo<SocketAddr>, headers: HeaderMap) -> Answer {
    check_may_manage_recordings(&shared, from, &headers)?;
    shared.hub.ask_recorder(|tag| Request::StopRecording { tag }).await.map_err(refused)?;
    Ok(StatusCode::NO_CONTENT)
}

/// Starts a new recording in the folder that the body names. Only from this
/// computer, because it can make folders anywhere.
async fn change_folder(
    State(shared): State<Shared>,
    ConnectInfo(from): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    folder: String,
) -> Answer {
    check_may_manage_recordings(&shared, from, &headers)?;
    if !is_here(from, &headers) {
        return Err(Problem(StatusCode::FORBIDDEN, "Only the computer that runs the server can change this".into()));
    }
    let folder = folder.trim().to_string();
    if !folder.starts_with('/') || folder.contains(char::is_control) {
        return Err(refused("Give the whole path of the folder, from / on"));
    }
    shared.hub.ask_recorder(|tag| Request::StartNew { tag, folder }).await.map_err(refused)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn rename(
    State(shared): State<Shared>,
    ConnectInfo(from): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Part(name): Part<String>,
    title: String,
) -> Answer {
    check_may_manage_recordings(&shared, from, &headers)?;
    let title = sessions::one_line(&title).into_bytes();
    let path = find(&shared.hub, &name)?;
    if shared.hub.present().as_ref() == Some(&path) {
        shared.hub.keep(TITLE, title);
        return Ok(StatusCode::NO_CONTENT);
    }
    blocking(move || {
        let mut writer = Writer::open(&path).map_err(failed)?;
        writer.keep_file(TITLE, record::now(), &title).map_err(failed)?;
        Ok(StatusCode::NO_CONTENT)
    })
    .await
}

async fn remove(
    State(shared): State<Shared>,
    ConnectInfo(from): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Part(name): Part<String>,
) -> Answer {
    check_may_manage_recordings(&shared, from, &headers)?;
    let path = find(&shared.hub, &name)?;
    if shared.hub.present().is_none_or(|present| present == path) {
        return Err(refused("This recording is in use. Start a new one first"));
    }
    blocking(move || {
        let [recording, journals @ ..] = sessions::files_of(&path);
        std::fs::remove_file(recording).map_err(failed)?;
        for journal in journals {
            // Often there is none.
            let _ = std::fs::remove_file(journal);
        }
        println!("Deleted {}", path.display());
        Ok(StatusCode::NO_CONTENT)
    })
    .await
}

async fn download(State(shared): State<Shared>, Part(name): Part<String>) -> Answer<Response> {
    let path = find(&shared.hub, &name)?;
    let _one_at_a_time = shared.copying.acquire().await.map_err(failed)?;
    let file = blocking(move || {
        let [_, journal, _] = sessions::files_of(&path);
        if journal.metadata().is_ok_and(|file| file.len() > 0) {
            // The file alone is not complete while it is being written.
            let scratch = Scratch::beside(&path);
            Reader::open(&path).and_then(|reader| reader.copy_to(&scratch.0)).map_err(failed)?;
            return std::fs::File::open(&scratch.0).map_err(failed);
        }
        std::fs::File::open(&path).map_err(failed)
    })
    .await?;
    send_file(file, &name, "application/vnd.sqlite3").await
}

/// A recording as a table. `firstbeep export` makes it, in a program of its own.
async fn download_table(State(shared): State<Shared>, Part((name, table)): Part<(String, String)>) -> Answer<Response> {
    let table = TABLES.into_iter().find(|known| *known == table);
    let table = table.ok_or_else(|| Problem(StatusCode::NOT_FOUND, "There is no such table".into()))?;
    let path = find(&shared.hub, &name)?;
    let _one_at_a_time = shared.copying.acquire().await.map_err(failed)?;
    let file = blocking(move || {
        let scratch = Scratch::beside(&path);
        run_tool(Command::new(tool()?).arg("export").arg(&path).arg(&scratch.0)).map_err(failed)?;
        std::fs::File::open(scratch.0.join(table)).map_err(failed)
    })
    .await?;
    send_file(file, &format!("{}-{table}", stem_of(&name)), "text/csv; charset=utf-8").await
}

/// Which test, procedure or runsheet a report is about. All, if it is not said.
#[derive(serde::Deserialize)]
struct Wanted {
    run: Option<u64>,
}

/// What the tests showed, as a page to print. `firstbeep report` makes it.
async fn show_report(
    State(shared): State<Shared>,
    Part(name): Part<String>,
    Query(Wanted { run }): Query<Wanted>,
) -> Answer<Response> {
    let path = find(&shared.hub, &name)?;
    let _one_at_a_time = shared.copying.acquire().await.map_err(failed)?;
    let file = blocking(move || {
        let scratch = Scratch::beside(&path);
        let mut command = Command::new(tool()?);
        command.arg("report").arg(&path).arg(&scratch.0);
        if let Some(run) = run {
            command.args(["--run", &run.to_string()]);
        }
        // Mostly because there is no such run.
        run_tool(&mut command).map_err(refused)?;
        std::fs::File::open(&scratch.0).map_err(failed)
    })
    .await?;
    let end = run.map_or("report".into(), |run| format!("run-{run}-report"));
    let saved_as = format!("inline; filename=\"{}-{end}.html\"", stem_of(&name));
    let mut response = send_file(file, &name, "text/html; charset=utf-8").await?;
    let set = response.headers_mut();
    set.insert(header::CONTENT_DISPOSITION, HeaderValue::from_str(&saved_as).map_err(failed)?);
    set.insert(header::CONTENT_SECURITY_POLICY, HeaderValue::from_static(REPORT_POLICY));
    Ok(response)
}

/// The `firstbeep` program, which is installed next to this one.
fn tool() -> Answer<PathBuf> {
    Ok(std::env::current_exe().map_err(failed)?.with_file_name("firstbeep"))
}

/// Runs it to its end. An error is what it complained about.
fn run_tool(command: &mut Command) -> Result<(), String> {
    let output = command.output().map_err(|e| format!("firstbeep: {e}"))?;
    if output.status.success() { Ok(()) } else { Err(String::from_utf8_lossy(&output.stderr).trim().into()) }
}

/// Sends a file bit by bit, however large it is.
async fn send_file(file: std::fs::File, name: &str, kind: &'static str) -> Answer<Response> {
    let length = file.metadata().map_err(failed)?.len();
    let pieces = stream::unfold(tokio::fs::File::from_std(file), |mut file| async move {
        let mut piece = vec![0; 64 * 1024];
        match file.read(&mut piece).await {
            Ok(0) => None,
            Ok(count) => {
                piece.truncate(count);
                Some((Ok(Bytes::from(piece)), file))
            }
            Err(problem) => Some((Err(problem), file)),
        }
    });
    let saved_as = HeaderValue::from_str(&format!("attachment; filename=\"{name}\"")).map_err(failed)?;
    let mut response = Body::from_stream(pieces).into_response();
    let set = response.headers_mut();
    set.insert(header::CONTENT_TYPE, HeaderValue::from_static(kind));
    set.insert(header::CONTENT_LENGTH, length.into());
    set.insert(header::CONTENT_DISPOSITION, saved_as);
    Ok(response)
}

/// Takes in a recording from elsewhere. It gets a place in the list only once it
/// has arrived in full and proved to be sound.
async fn import(
    State(shared): State<Shared>,
    ConnectInfo(from): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    body: Body,
) -> Answer {
    check_may_manage_recordings(&shared, from, &headers)?;
    let length = |name: HeaderName| headers.get(name)?.to_str().ok()?.parse::<u64>().ok();
    let length = length(header::CONTENT_LENGTH).ok_or_else(|| refused("The size of the file is not known"))?;
    let folder = shared.hub.folder();
    let free = free_space(&folder).map_err(failed)?;
    if length.saturating_add(RESERVE) > free {
        return Err(refused("The disk is too full. One gigabyte has to stay free for recording"));
    }
    let scratch = Scratch::beside(&folder.join("import"));
    let mut file = tokio::fs::File::create(&scratch.0).await.map_err(failed)?;
    let mut pieces = body.into_data_stream();
    while let Some(piece) = pieces.next().await {
        let piece = piece.map_err(|_| refused("The file did not arrive in full"))?;
        file.write_all(&piece).await.map_err(failed)?;
    }
    file.sync_all().await.map_err(failed)?;
    drop(file);
    blocking(move || {
        let place = place_for(&scratch.0, &folder).map_err(refused)?;
        std::fs::rename(&scratch.0, &place).map_err(failed)?;
        println!("Imported {}", place.display());
        Ok(StatusCode::NO_CONTENT)
    })
    .await
}

/// Checks a file from elsewhere, and finds a name for it.
fn place_for(file: &Path, folder: &Path) -> Result<PathBuf, String> {
    let foreign = "This is not a FirstBeep recording";
    let reader = Reader::open(file).map_err(|_| foreign.to_string())?;
    if !reader.is_plain().map_err(|_| foreign.to_string())? {
        return Err(foreign.into());
    }
    let is_damaged = reader.damage().map_or(true, |found| !found.is_empty());
    if is_damaged {
        return Err("The recording is damaged, so it was not imported".into());
    }
    let first = reader.records(0, 1).map_err(|e| e.to_string())?;
    let first = first.first().ok_or("There is nothing in this recording")?;
    let stamp = sessions::stamp(first.t).replace(':', "");
    let mut names = (1..1_000).map(|number| match number {
        1 => format!("{stamp}Z{IMPORTED}.db"),
        _ => format!("{stamp}Z{IMPORTED}-{number}.db"),
    });
    names.find(|name| !folder.join(name).exists()).map(|name| folder.join(name)).ok_or("There are too many".into())
}

/// A file or folder that is only needed for a moment. An open file can still be
/// read after its name is gone.
struct Scratch(PathBuf);

impl Scratch {
    fn beside(path: &Path) -> Scratch {
        static NUMBER: AtomicU64 = AtomicU64::new(0);
        let name = format!("{SCRATCH}{}-{}", std::process::id(), NUMBER.fetch_add(1, Relaxed));
        Scratch(path.with_file_name(name))
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        remove_scratch(&self.0);
    }
}

fn remove_scratch(path: &Path) {
    if path.is_dir() {
        let _ = std::fs::remove_dir_all(path);
    } else {
        sessions::files_of(path).iter().for_each(|file| {
            let _ = std::fs::remove_file(file);
        });
    }
}

/// Removes what a server that was killed left behind.
pub fn tidy(folder: &Path) {
    let files = std::fs::read_dir(folder).into_iter().flatten().filter_map(|file| Some(file.ok()?.path()));
    files.filter(|path| name_of(path).starts_with(SCRATCH)).for_each(|path| remove_scratch(&path));
}
