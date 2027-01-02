//! Which session is written to: opens one at the start, and changes to another
//! or stops when a person asks for it.

use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::mpsc::Sender;

use crate::say::say;
use firstbeep_link::record::now;
use firstbeep_link::session::{self, Reader, Writer};
use firstbeep_link::{Incident, IncidentKind, folder};

/// A session that ended without being closed is continued if it is this recent.
const CONTINUE_WITHIN: i64 = 10 * 60 * 1_000_000_000;

/// A session that others have to change to.
pub struct Change {
    pub session: PathBuf,
    /// Has to come safely onto the disk, and is closed then.
    pub before: Writer,
}

pub struct Recording {
    /// Number of the file, which a new one with the same name would not have.
    file: Option<u64>,
    pub writer: Writer,
    pub is_stopped: bool,
    /// Where recordings go unless a person chose another folder.
    usual: PathBuf,
    /// The way to the thread that looks after the disk.
    changes: Sender<Change>,
}

impl Recording {
    /// Continues a session that was cut off a moment ago, or starts a new one.
    /// A folder that is gone, such as one on a disk that was taken out, must not
    /// keep the recorder from recording.
    pub fn open(usual: PathBuf, starts_new: bool, changes: Sender<Change>) -> Result<Recording, String> {
        let chosen = folder::chosen(&usual);
        let mut writer = Err(session::Error::InvalidPath(chosen.clone()));
        if chosen != usual && chosen.is_dir() {
            writer = open_in(&chosen, starts_new);
        }
        if let (Err(problem), true) = (&writer, chosen != usual) {
            say!("Recordings cannot go to {}, so they go to the usual folder: {problem}", chosen.display());
        }
        let writer = writer.or_else(|_| {
            let _ = std::fs::create_dir_all(&usual);
            open_in(&usual, starts_new)
        });
        let writer = writer.map_err(|e| format!("{}: {e}", usual.display()))?;
        Ok(Recording { file: number_of(&writer), writer, is_stopped: false, usual, changes })
    }

    /// Whether the file is not there any more, or is another one: someone has removed it or
    /// its folder. Writing goes on without an error then, but nothing can be found later.
    pub fn is_gone(&self) -> bool {
        !self.is_stopped && std::fs::metadata(self.writer.path()).ok().map(|file| file.ino()) != self.file
    }

    fn folder(&self) -> &Path {
        self.writer.path().parent().unwrap_or(&self.usual)
    }

    /// Changes to a new session. The present one goes on if that fails. An empty
    /// name means the present folder.
    pub fn start_new(&mut self, wanted: &str) -> Result<(), String> {
        let folder = if wanted.is_empty() { self.folder().to_owned() } else { PathBuf::from(wanted) };
        if !folder.is_absolute() {
            return Err("Give the whole path of the folder, from / on".into());
        }
        std::fs::create_dir_all(&folder).map_err(|e| format!("{}: {e}", folder.display()))?;
        let path = folder.join(session::new_name().map_err(|e| e.to_string())?);
        if path.exists() {
            return Err("A recording was started this very second. Try again".into());
        }
        let explain = |e: session::Error| format!("Nothing can be recorded in {}: {e}", folder.display());
        let started = Incident { t: now(), kind: IncidentKind::Started, count: 0 };
        let next = Writer::open(&path).and_then(|mut next| next.note(&started).map(|()| next)).map_err(explain)?;
        if !wanted.is_empty() {
            folder::choose(&self.usual, &folder).map_err(|e| format!("The folder cannot be remembered: {e}"))?;
        }
        self.close();
        self.file = number_of(&next);
        let before = std::mem::replace(&mut self.writer, next);
        self.is_stopped = false;
        // If nobody takes it, the disk thread has failed, and the program ends.
        let _ = self.changes.send(Change { session: path, before });
        Ok(())
    }

    /// Closes the session for good, unless that has been done.
    pub fn close(&mut self) {
        if !std::mem::replace(&mut self.is_stopped, true) {
            let stopped = Incident { t: now(), kind: IncidentKind::Stopped, count: 0 };
            if let Err(problem) = self.writer.note(&stopped) {
                say!("The end could not be noted: {problem}");
            }
        }
    }
}

fn number_of(writer: &Writer) -> Option<u64> {
    std::fs::metadata(writer.path()).ok().map(|file| file.ino())
}

fn open_in(folder: &Path, starts_new: bool) -> session::Result<Writer> {
    let cut_off = newest(folder).filter(|_| !starts_new).filter(|path| was_cut_off(path).unwrap_or(false));
    let path = match cut_off {
        Some(path) => path,
        None => folder.join(session::new_name()?),
    };
    Writer::open(&path)
}

fn newest(folder: &Path) -> Option<PathBuf> {
    // Names begin with the date.
    folder::recordings(folder).filter(|path| !folder::name_of(path).contains(folder::IMPORTED)).max()
}

fn was_cut_off(path: &Path) -> session::Result<bool> {
    let reader = Reader::open(path)?;
    let last = reader.incidents()?.last().copied();
    let (_, last_id) = reader.bounds()?;
    let last_record = reader.records(last_id.saturating_sub(1), 1)?.first().map_or(0, |record| record.t);
    let latest = last_record.max(last.map_or(0, |incident| incident.t));
    let was_closed = last.is_some_and(|incident| incident.kind == IncidentKind::Stopped);
    Ok(!was_closed && now().saturating_sub(latest) < CONTINUE_WITHIN)
}
