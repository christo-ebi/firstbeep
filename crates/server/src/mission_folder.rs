//! What the screens write next to the mission file: what the Bench page shows,
//! and the runsheets. The mission file itself is never written.
//!
//! People can edit these files too. Whoever changes one says what was in it
//! before, so that nobody writes over what someone else has just done.

use std::io::ErrorKind;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};

use axum::extract::{ConnectInfo, Path as Part, Query, State};
use axum::http::{HeaderMap, StatusCode};
use firstbeep_core::mission::folder::{BENCH, RUNSHEETS, beside};
use firstbeep_core::mission::{Layout, install};
use firstbeep_link::folder::name_of;
use firstbeep_link::web::ToScreen;

use crate::answers::{Answer, blocking, check_may_change, failed, refused};
use crate::hub::Hub;
use crate::web::Shared;

/// Stands between texts in a list, and in no runsheet.
const RECORD: char = '\u{1e}';
/// Larger files are no runsheets.
const LARGEST: usize = 256 * 1024;

/// The body has a line for each unit, see [`Layout::to_text`]. An empty one means
/// everything.
pub async fn change_bench(
    State(shared): State<Shared>,
    ConnectInfo(from): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    body: String,
) -> Answer {
    check_may_change(&shared, from, &headers)?;
    blocking(move || {
        let hub = &shared.hub;
        install(hub.mission);
        let layout = if body.trim().is_empty() { Layout::everything() } else { Layout::read(&body) };
        if layout.0.is_empty() {
            return Err(refused("Nothing of this is in the mission"));
        }
        let file = beside(hub.tests.mission(), BENCH);
        let mut known = hub.bench();
        if read(&file)? != *known {
            return Err(refused(
                "bench.kdl has been changed by hand. Run `firstbeep reload` first, so that nothing is lost",
            ));
        }
        let new = layout.to_file().unwrap_or_default();
        write(&file, &new)?;
        known.clone_from(&new);
        hub.keep(BENCH, new.clone().into_bytes());
        // Still under the lock, so that screens hear of changes in their order.
        hub.tell_screens(&ToScreen::Bench(new));
        Ok(StatusCode::NO_CONTENT)
    })
    .await
}

/// All runsheets: the name of each file, and from the next line on its text.
pub async fn runsheets(State(shared): State<Shared>) -> Answer<String> {
    blocking(move || {
        let folder = beside(shared.hub.tests.mission(), RUNSHEETS);
        let files = std::fs::read_dir(folder).into_iter().flatten().filter_map(|file| Some(file.ok()?.path()));
        let mut files: Vec<PathBuf> = files.filter(|path| is_runsheet(&name_of(path))).collect();
        files.sort();
        let text = |path: PathBuf| {
            let text = std::fs::read_to_string(&path).ok().filter(|text| text.len() <= LARGEST)?;
            Some(format!("{}\n{}", name_of(&path), text.replace(RECORD, " ")))
        };
        Ok(files.into_iter().filter_map(text).collect::<Vec<_>>().join(&RECORD.to_string()))
    })
    .await
}

/// A plain name, which cannot lead anywhere else.
fn is_runsheet(name: &str) -> bool {
    let is_plain = |c: char| c.is_alphanumeric() || " ._-()".contains(c);
    name.ends_with(".txt") && !name.starts_with('.') && name.len() <= 120 && name.chars().all(is_plain)
}

#[derive(serde::Deserialize)]
pub struct Before {
    /// The name that the file had, if it gets a new one.
    was: Option<String>,
}

/// The body holds what was in the file before, and what it should hold. For a
/// new file, the first part is empty.
pub async fn save_runsheet(
    State(shared): State<Shared>,
    ConnectInfo(from): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Part(name): Part<String>,
    Query(Before { was }): Query<Before>,
    body: String,
) -> Answer {
    check_may_change(&shared, from, &headers)?;
    blocking(move || {
        let (before, after) = body.split_once(RECORD).ok_or_else(|| refused("The old text is missing"))?;
        if after.trim().is_empty() || after.len() > LARGEST {
            return Err(refused("A runsheet needs a name, and cannot be longer than 256 kB"));
        }
        let place = |name: &str| runsheet(&shared.hub, name);
        let _one_at_a_time = shared.hub.bench();
        let file = place(&name)?;
        match was.filter(|was| *was != name) {
            Some(was) => {
                let old = place(&was)?;
                check_same(&old, before)?;
                check_same(&file, "")?;
                write(&file, after)?;
                write(&old, "")?;
            }
            None => {
                check_same(&file, before)?;
                write(&file, after)?;
            }
        }
        shared.hub.tell_screens(&ToScreen::RunsheetsChanged);
        Ok(StatusCode::NO_CONTENT)
    })
    .await
}

/// The body holds what is in the file.
pub async fn delete_runsheet(
    State(shared): State<Shared>,
    ConnectInfo(from): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Part(name): Part<String>,
    before: String,
) -> Answer {
    check_may_change(&shared, from, &headers)?;
    blocking(move || {
        let _one_at_a_time = shared.hub.bench();
        let file = runsheet(&shared.hub, &name)?;
        check_same(&file, &before)?;
        write(&file, "")?;
        shared.hub.tell_screens(&ToScreen::RunsheetsChanged);
        Ok(StatusCode::NO_CONTENT)
    })
    .await
}

fn runsheet(hub: &Hub, name: &str) -> Answer<PathBuf> {
    let folder = beside(hub.tests.mission(), RUNSHEETS);
    if is_runsheet(name) { Ok(folder.join(name)) } else { Err(refused("This is no name for a runsheet")) }
}

fn check_same(file: &Path, before: &str) -> Answer<()> {
    if read(file)? == before {
        return Ok(());
    }
    Err(refused(format!("{} has been changed by someone else", name_of(file))))
}

/// The text of a file. Empty if there is none.
fn read(file: &Path) -> Answer<String> {
    match std::fs::read_to_string(file) {
        Err(problem) if problem.kind() == ErrorKind::NotFound => Ok(String::new()),
        other => other.map_err(|e| failed(format!("{} cannot be read: {e}", file.display()))),
    }
}

/// Writes a file as a whole or not at all. Without text, it is removed.
pub fn write(file: &Path, text: &str) -> Answer<()> {
    // A link stays a link.
    let file = file.canonicalize().unwrap_or_else(|_| file.into());
    let new = file.with_extension("new");
    let write = || {
        if text.is_empty() {
            return match std::fs::remove_file(&file) {
                Err(problem) if problem.kind() != ErrorKind::NotFound => Err(problem),
                _ => Ok(()),
            };
        }
        if let Some(folder) = file.parent() {
            std::fs::create_dir_all(folder)?;
        }
        std::fs::write(&new, text)?;
        std::fs::File::open(&new)?.sync_all()?;
        std::fs::rename(&new, &file)
    };
    write().map_err(|problem| {
        let _ = std::fs::remove_file(&new);
        failed(format!("{} cannot be written: {problem}", file.display()))
    })
}
