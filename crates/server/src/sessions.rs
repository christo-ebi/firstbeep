//! Reads sessions from the disk.

use std::path::{Path, PathBuf};

use firstbeep_core::format;
use firstbeep_link::folder::{self, name_of};
use firstbeep_link::record::seconds;
use firstbeep_link::session::{Error, Result};
use firstbeep_link::{IncidentKind, Reader, Record};

/// Under this name a recording keeps what a person called it.
pub const TITLE: &str = "title";

/// A session in the list of recordings.
pub struct Entry {
    pub name: String,
    pub first_t: i64,
    pub last_t: i64,
    pub records: u64,
    pub bytes: u64,
    /// Datagrams and records that are known to be missing.
    pub lost: u64,
    /// It was never closed. Usual for the present one.
    pub is_open: bool,
    pub title: String,
    pub mission: String,
}

/// Newest first. Files that are not sessions are left out.
pub fn list(folder: &Path) -> Vec<Entry> {
    let mut entries: Vec<Entry> = folder::recordings(folder).filter_map(|path| entry(&path).ok()).collect();
    entries.sort_by(|a, b| (b.first_t, &b.name).cmp(&(a.first_t, &a.name)));
    entries
}

fn entry(path: &Path) -> Result<Entry> {
    let reader = Reader::open(path)?;
    let (first, last) = reader.bounds()?;
    let incidents = reader.incidents()?;
    let begin = incidents.first().map_or(0, |incident| incident.t);
    let at = |before: u64| reader.records(before, 1).map(|records| records.first().map_or(begin, |record| record.t));
    let text = |name| reader.file(name).map(|bytes| String::from_utf8_lossy(&bytes.unwrap_or_default()).into_owned());
    Ok(Entry {
        name: name_of(path),
        first_t: at(first.saturating_sub(1))?,
        last_t: at(last.saturating_sub(1))?,
        // Numbers without gaps, unless something could not be stored.
        records: if last == 0 { 0 } else { last - first + 1 },
        bytes: files_of(path).iter().filter_map(|file| Some(file.metadata().ok()?.len())).sum(),
        lost: incidents.iter().filter(|incident| incident.kind.is_loss()).map(|incident| incident.count).sum(),
        is_open: incidents.last().is_some_and(|incident| incident.kind != IncidentKind::Stopped),
        title: one_line(&text(TITLE)?),
        mission: mission_name(&text("mission.kdl")?),
    })
}

/// The file of a recording and the journal that can lie next to it.
pub fn files_of(path: &Path) -> [PathBuf; 3] {
    ["", "-wal", "-shm"].map(|end| {
        let mut file = path.as_os_str().to_owned();
        file.push(end);
        file.into()
    })
}

/// Text that fits into a list: one line, and not too long.
pub fn one_line(text: &str) -> String {
    const LONGEST: usize = 80;
    let text: String = text.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
    text.trim().chars().take(LONGEST).collect()
}

/// The name in a mission file. The whole file is not read, because a loaded
/// mission stays in memory.
fn mission_name(text: &str) -> String {
    let line = text.lines().find_map(|line| line.trim_start().strip_prefix("mission "));
    one_line(line.and_then(|line| line.split('"').nth(1)).unwrap_or_default())
}

/// The file of a session. None if the name leads anywhere else.
pub fn find(folder: &Path, name: &str) -> Option<PathBuf> {
    let is_plain = name.ends_with(".db") && !name.contains(['/', '\\']) && !name.starts_with('.');
    Some(folder.join(name)).filter(|path| is_plain && path.is_file())
}

/// The list as text, one session a line, with tabs between the cells. Times are
/// in seconds since 1970.
pub fn as_text(entries: &[Entry]) -> String {
    let line = |e: &Entry| {
        let numbers = format!("{}\t{}\t{}\t{}", seconds(e.first_t), seconds(e.last_t), e.records, e.bytes);
        format!("{}\t{numbers}\t{}\t{}\t{}\t{}\n", e.name, e.lost, u8::from(e.is_open), e.title, e.mission)
    };
    entries.iter().map(line).collect()
}

/// Reads records a page at a time.
pub struct Pages {
    reader: Reader,
    after: u64,
    end: u64,
}

impl Pages {
    const PAGE: usize = 2_000;

    /// Records after number `after`, up to `end`.
    pub fn new(reader: Reader, after: u64, end: u64) -> Pages {
        Pages { reader, after, end }
    }

    pub fn next(&mut self) -> std::result::Result<Vec<Record>, Error> {
        let mut page = self.reader.records(self.after, Pages::PAGE)?;
        page.retain(|record| record.id <= self.end);
        self.after = page.last().map_or(self.end, |record| record.id);
        Ok(page)
    }
}

/// For messages to people.
pub fn stamp(t: i64) -> String {
    format::stamp(seconds(t))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_sessions_can_be_opened() {
        let folder = std::env::temp_dir().join(format!("firstbeep-find-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("a.db"), "").unwrap();
        std::fs::write(folder.join("b.txt"), "").unwrap();
        assert!(find(&folder, "a.db").is_some());
        for name in ["../a.db", "/etc/a.db", "b.txt", "c.db", "", ".db", "..\\a.db"] {
            assert!(find(&folder, name).is_none(), "{name}");
        }
        // Not a session, although it is called one.
        assert!(list(&folder).is_empty());
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn names_fit_into_the_list() {
        assert_eq!(mission_name("// mission \"no\"\n\nmission \"Flat\tSat\" standard=\"pus\" {"), "Flat Sat");
        assert_eq!(mission_name("mission") + &mission_name(""), "");
        assert_eq!(one_line(" a\tb\nc "), "a b c");
        assert_eq!(one_line(&"é".repeat(200)).chars().count(), 80);
    }
}
