//! The database of one session: a single SQLite file that any tool can open.
//!
//! One [`Writer`] adds to it while any number of [`Reader`]s look on. What has
//! been committed survives a crash of the program. What has been synced
//! survives a loss of power too, see [`Writer::commit`] and [`Syncer`].

use std::fs::File;
use std::path::{Path, PathBuf};
use std::time::Duration;

use rusqlite::{Connection, OpenFlags, OptionalExtension, Row, params};

use crate::record::{Incident, IncidentKind, Record, RecordKind};

pub use rusqlite::Error;
pub type Result<T> = std::result::Result<T, Error>;

/// Version of the tables below. A file of a newer version is not touched.
const VERSION: i64 = 1;
/// Marks the file as one of ours. The letters are of an earlier name, and stay so
/// that older recordings can be opened.
const APPLICATION: i64 = 0x5361_744C;
const TABLES: &str = "
    CREATE TABLE IF NOT EXISTS record (
        id    INTEGER PRIMARY KEY,  -- counts up by one
        t     INTEGER NOT NULL,     -- nanoseconds since 1970
        kind  INTEGER NOT NULL,     -- 0 telemetry, 1 command, 2 note, 3 test step, 4 run or alert, 5 who sends the next
        bytes BLOB NOT NULL         -- the whole datagram
    );
    CREATE TABLE IF NOT EXISTS incident (
        t     INTEGER NOT NULL,     -- nanoseconds since 1970
        kind  INTEGER NOT NULL,     -- 0 started, 1 stopped, 2 and 3 lost, 4 not stored, 5 not sent
        count INTEGER NOT NULL      -- how many
    );
    CREATE TABLE IF NOT EXISTS file (
        name  TEXT PRIMARY KEY,     -- such as mission.kdl
        t     INTEGER NOT NULL,
        bytes BLOB NOT NULL
    );
";
/// Bytes in a page of the file. A commit writes whole pages, and most commits
/// hold only a packet or two.
const PAGE: i64 = 1024;
/// How long to wait for another program that uses the file.
const PATIENCE: Duration = Duration::from_secs(5);
/// The same while recording. What arrives is shown only after it, and must not get old.
const WRITE_WITHIN: Duration = Duration::from_secs(1);

/// How safe a commit has to be before it returns.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Safety {
    /// Survives a crash of the program. The [`Syncer`] does the rest.
    Program,
    /// Survives a loss of power as well. Waits for the disk.
    Power,
}

pub struct Writer {
    database: Connection,
    path: PathBuf,
    next_id: u64,
}

impl Writer {
    /// Opens a session, or starts one if there is no such file.
    pub fn open(path: &Path) -> Result<Writer> {
        let database = Connection::open(path)?;
        database.busy_timeout(PATIENCE)?;
        let version: i64 = database.pragma_query_value(None, "user_version", |row| row.get(0))?;
        let application: i64 = database.pragma_query_value(None, "application_id", |row| row.get(0))?;
        if version > VERSION || (application != 0 && application != APPLICATION) {
            return Err(Error::InvalidPath(path.into()));
        }
        // Has no effect on a file that exists.
        database.pragma_update(None, "page_size", PAGE)?;
        database.pragma_update(None, "journal_mode", "WAL")?;
        database.pragma_update(None, "synchronous", "NORMAL")?;
        // The syncer moves the journal into the file, so that writing never waits.
        database.pragma_update(None, "wal_autocheckpoint", 0)?;
        database.execute_batch(TABLES)?;
        database.pragma_update(None, "application_id", APPLICATION)?;
        database.pragma_update(None, "user_version", VERSION)?;
        // Imported files may bring definitions of their own. They must not run.
        database.pragma_update(None, "trusted_schema", "OFF")?;
        let last: Option<i64> = database.query_row("SELECT max(id) FROM record", [], |row| row.get(0))?;
        database.busy_timeout(WRITE_WITHIN)?;
        Ok(Writer { database, path: path.into(), next_id: last.map_or(1, |id| id.unsigned_abs() + 1) })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// How long to wait for a file that another program keeps to itself.
    pub fn be_patient(&self, is_patient: bool) {
        let _ = self.database.busy_timeout(if is_patient { WRITE_WITHIN } else { Duration::from_millis(20) });
    }

    /// The number that the next record gets.
    pub fn next_id(&self) -> u64 {
        self.next_id
    }

    /// Leaves out a number, for a record that could not be stored but was shown.
    pub fn skip_id(&mut self) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    /// Stores records all together or not at all, and gives them their numbers.
    pub fn commit(&mut self, records: &mut [Record], safety: Safety) -> Result<()> {
        if safety == Safety::Power {
            self.database.pragma_update(None, "synchronous", "FULL")?;
        }
        let result = self.insert(records);
        if safety == Safety::Power {
            self.database.pragma_update(None, "synchronous", "NORMAL")?;
        }
        result
    }

    fn insert(&mut self, records: &mut [Record]) -> Result<()> {
        let mut next = self.next_id;
        let transaction = self.database.transaction()?;
        {
            let mut insert =
                transaction.prepare_cached("INSERT INTO record (id, t, kind, bytes) VALUES (?1, ?2, ?3, ?4)")?;
            for record in records.iter_mut() {
                record.id = next;
                insert.execute(params![as_signed(record.id), record.t, record.kind as u8, record.bytes])?;
                next += 1;
            }
        }
        transaction.commit()?;
        self.next_id = next;
        Ok(())
    }

    pub fn note(&mut self, incident: &Incident) -> Result<()> {
        let mut insert = self.database.prepare_cached("INSERT INTO incident (t, kind, count) VALUES (?1, ?2, ?3)")?;
        insert.execute(params![incident.t, incident.kind as u8, as_signed(incident.count)])?;
        Ok(())
    }

    /// Keeps a file with the session, such as the mission file. If it is the same
    /// as before, its time stays, so that it is known since when it was in use.
    pub fn keep_file(&mut self, name: &str, t: i64, bytes: &[u8]) -> Result<()> {
        let query = "INSERT INTO file (name, t, bytes) VALUES (?1, ?2, ?3)
                     ON CONFLICT (name) DO UPDATE SET t = excluded.t, bytes = excluded.bytes
                     WHERE bytes IS NOT excluded.bytes";
        self.database.execute(query, params![name, t, bytes])?;
        Ok(())
    }

    /// Moves everything into the database file, so that it can be copied alone.
    /// Waits for programs that are reading.
    pub fn finish(&self) -> Result<()> {
        self.database.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(()))
    }

    /// Starts the journal again from its beginning, if nobody is reading. Quick
    /// if the [`Syncer`] has tidied just before. Without this the journal would
    /// grow for as long as packets keep coming.
    pub fn restart_journal(&self) -> Result<()> {
        self.database.busy_timeout(Duration::ZERO)?;
        let result = self.finish();
        self.database.busy_timeout(PATIENCE)?;
        result
    }

    /// Sum of the counts of one kind of incident.
    pub fn total(&self, kind: IncidentKind) -> Result<u64> {
        let query = "SELECT coalesce(sum(count), 0) FROM incident WHERE kind = ?1";
        self.database.query_row(query, [kind as u8], |row| row.get::<_, i64>(0)).map(i64::unsigned_abs)
    }
}

/// File name for a session that starts now, such as `2026-12-30T164500Z.db`.
pub fn new_name() -> Result<String> {
    // SQLite knows the calendar.
    let query = "SELECT strftime('%Y-%m-%dT%H%M%SZ.db', 'now')";
    Connection::open_in_memory()?.query_row(query, [], |row| row.get(0))
}

/// Brings what was committed safely onto the disk, on a thread of its own.
pub struct Syncer {
    database: Connection,
    journal: File,
}

impl Syncer {
    /// For a session that a [`Writer`] has opened.
    pub fn open(path: &Path) -> std::result::Result<Syncer, String> {
        let database = Connection::open(path).map_err(|e| e.to_string())?;
        database.busy_timeout(PATIENCE).map_err(|e| e.to_string())?;
        let mut journal = path.as_os_str().to_owned();
        journal.push("-wal");
        let journal = File::open(PathBuf::from(journal)).map_err(|e| e.to_string())?;
        Ok(Syncer { database, journal })
    }

    /// Returns once everything committed so far would survive a loss of power.
    pub fn sync(&self) -> std::io::Result<()> {
        self.journal.sync_data()
    }

    /// Bytes in the journal.
    pub fn journal_size(&self) -> u64 {
        self.journal.metadata().map_or(0, |file| file.len())
    }

    /// Moves the journal into the database file, without holding up the writer.
    pub fn tidy(&self) -> Result<()> {
        self.database.query_row("PRAGMA wal_checkpoint(PASSIVE)", [], |_| Ok(()))
    }
}

/// Looks at a session, also while it is being recorded.
pub struct Reader {
    database: Connection,
}

/// A summary of a session.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Overview {
    pub first_id: u64,
    pub last_id: u64,
    pub records: u64,
    pub commands: u64,
    pub first_t: i64,
    pub last_t: i64,
}

impl Reader {
    pub fn open(path: &Path) -> Result<Reader> {
        let database = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        database.busy_timeout(PATIENCE)?;
        database.pragma_update(None, "trusted_schema", "OFF")?;
        let application: i64 = database.pragma_query_value(None, "application_id", |row| row.get(0))?;
        let version: i64 = database.pragma_query_value(None, "user_version", |row| row.get(0))?;
        if application != APPLICATION || version > VERSION {
            return Err(Error::InvalidPath(path.into()));
        }
        // A view could give records without an end.
        let query =
            "SELECT count(*) FROM sqlite_schema WHERE type = 'table' AND name IN ('record', 'incident', 'file')";
        if database.query_row(query, [], |row| row.get::<_, i64>(0))? != 3 {
            return Err(Error::InvalidPath(path.into()));
        }
        Ok(Reader { database })
    }

    /// While it is being written, the newest records are in a file beside it.
    fn has_journal(&self) -> bool {
        let beside = self.database.path().map(|path| format!("{path}-wal"));
        beside.and_then(|path| std::fs::metadata(path).ok()).is_some_and(|file| file.len() > 0)
    }

    /// Numbers of the first and the last record, both 0 if there is none. Quick,
    /// however long the session is.
    pub fn bounds(&self) -> Result<(u64, u64)> {
        let end = |query| {
            self.database
                .query_row(query, [], |row| row.get::<_, Option<i64>>(0))
                .map(|id| id.map_or(0, i64::unsigned_abs))
        };
        Ok((end("SELECT min(id) FROM record")?, end("SELECT max(id) FROM record")?))
    }

    /// Goes through the whole session, which takes a while if it is long.
    pub fn overview(&self) -> Result<Overview> {
        let query = "SELECT coalesce(min(id), 0), coalesce(max(id), 0), count(*), coalesce(sum(kind = 1), 0),
                            coalesce(min(t), 0), coalesce(max(t), 0) FROM record";
        self.database.query_row(query, [], |row| {
            let number = |i| row.get::<_, i64>(i).map(i64::unsigned_abs);
            Ok(Overview {
                first_id: number(0)?,
                last_id: number(1)?,
                records: number(2)?,
                commands: number(3)?,
                first_t: row.get(4)?,
                last_t: row.get(5)?,
            })
        })
    }

    /// Up to `limit` records that follow the one with number `after`.
    pub fn records(&self, after: u64, limit: usize) -> Result<Vec<Record>> {
        let query = "SELECT id, t, kind, bytes FROM record WHERE id > ?1 ORDER BY id LIMIT ?2";
        let mut query = self.database.prepare_cached(query)?;
        let rows = query.query_map(params![as_signed(after), limit as i64], read_record)?;
        rows.filter_map(Result::transpose).collect()
    }

    /// The number before the first record at or after a time.
    ///
    /// Records are stored in the order in which they come, so their times rise
    /// with their numbers and can be searched by halving.
    pub fn id_before(&self, t: i64) -> Result<u64> {
        let (first, mut end) = self.bounds()?;
        let mut before = first.saturating_sub(1);
        while before < end {
            let middle = before + (end - before) / 2;
            // The first record after the middle, since numbers can be missing.
            match self.records(middle, 1)?.first() {
                Some(record) if record.t < t => before = record.id,
                _ => end = middle,
            }
        }
        Ok(before)
    }

    /// The last record of a kind, if it comes after number `after`.
    pub fn last_of(&self, kind: RecordKind, after: u64) -> Result<Option<Record>> {
        let query = "SELECT id, t, kind, bytes FROM record WHERE id > ?1 AND kind = ?2 ORDER BY id DESC LIMIT 1";
        Ok(self.database.query_row(query, params![as_signed(after), kind as u8], read_record).optional()?.flatten())
    }

    /// The last records of a kind, oldest first.
    pub fn last_ones_of(&self, kind: RecordKind, count: usize) -> Result<Vec<Record>> {
        let query = "SELECT id, t, kind, bytes FROM record WHERE kind = ?1 ORDER BY id DESC LIMIT ?2";
        let mut query = self.database.prepare_cached(query)?;
        let rows = query.query_map(params![kind as u8, count as i64], read_record)?;
        let mut records: Vec<Record> = rows.filter_map(Result::transpose).collect::<Result<_>>()?;
        records.reverse();
        Ok(records)
    }

    /// Up to `limit` records of a kind that follow the one with number `after`.
    pub fn records_of(&self, kind: RecordKind, after: u64, limit: usize) -> Result<Vec<Record>> {
        let query = "SELECT id, t, kind, bytes FROM record WHERE id > ?1 AND kind = ?2 ORDER BY id LIMIT ?3";
        let mut query = self.database.prepare_cached(query)?;
        let rows = query.query_map(params![as_signed(after), kind as u8, limit as i64], read_record)?;
        rows.filter_map(Result::transpose).collect()
    }

    pub fn incidents(&self) -> Result<Vec<Incident>> {
        let mut query = self.database.prepare("SELECT t, kind, count FROM incident ORDER BY rowid")?;
        let rows = query.query_map([], read_incident)?;
        rows.filter_map(Result::transpose).collect()
    }

    pub fn file(&self, name: &str) -> Result<Option<Vec<u8>>> {
        self.database.query_row("SELECT bytes FROM file WHERE name = ?1", [name], |row| row.get(0)).optional()
    }

    /// When a file was kept, in nanoseconds since 1970. A later one takes the
    /// place of an earlier one.
    pub fn kept_at(&self, name: &str) -> Result<Option<i64>> {
        self.database.query_row("SELECT t FROM file WHERE name = ?1", [name], |row| row.get(0)).optional()
    }

    /// Number ranges that are missing between the first and the last record.
    pub fn missing_ids(&self) -> Result<Vec<(u64, u64)>> {
        let query = "SELECT before + 1, id - 1 FROM
                         (SELECT id, lag(id) OVER (ORDER BY id) AS before FROM record) WHERE id > before + 1";
        let mut query = self.database.prepare(query)?;
        let rows = query
            .query_map([], |row| Ok((row.get::<_, i64>(0)?.unsigned_abs(), row.get::<_, i64>(1)?.unsigned_abs())))?;
        rows.collect()
    }

    /// Whether the file can be believed to hold nothing but a session. For files
    /// that come from elsewhere.
    pub fn is_plain(&self) -> Result<bool> {
        let query = "SELECT count(*) FROM sqlite_schema WHERE type NOT IN ('table', 'index')";
        let extras: i64 = self.database.query_row(query, [], |row| row.get(0))?;
        // Fails if a table or a column is missing.
        self.database.prepare("SELECT id, t, kind, bytes FROM record")?;
        self.database.prepare("SELECT t, kind, count FROM incident")?;
        self.database.prepare("SELECT name, t, bytes FROM file")?;
        Ok(extras == 0)
    }

    /// Writes a copy that is complete in itself, also while the session is being
    /// recorded.
    pub fn copy_to(&self, path: &Path) -> Result<()> {
        self.database.execute("VACUUM INTO ?1", [path.to_string_lossy()]).map(|_| ())
    }

    /// What SQLite finds wrong with the file itself. Empty if it is sound.
    pub fn damage(&self) -> Result<Vec<String>> {
        let mut query = self.database.prepare("PRAGMA integrity_check")?;
        let found: Vec<String> = query.query_map([], |row| row.get(0))?.collect::<Result<_>>()?;
        let mut found: Vec<String> = found.into_iter().filter(|line| line != "ok").collect();
        // SQLite does not mind if the end of the file is gone.
        if self.is_cut()? {
            found.push("The end of the file is missing. The last records are lost".into());
        }
        Ok(found)
    }

    /// Whether the file is shorter than it says itself. Quick, however long it is.
    pub fn is_cut(&self) -> Result<bool> {
        let number = |name| self.database.pragma_query_value(None, name, |row| row.get::<_, i64>(0));
        let expected = number("page_count")? * number("page_size")?;
        let size = self.database.path().and_then(|path| std::fs::metadata(path).ok()).map(|file| file.len());
        Ok(size.is_some_and(|size| size < as_unsigned(expected)) && !self.has_journal())
    }
}

fn as_unsigned(number: i64) -> u64 {
    number.unsigned_abs()
}

/// SQLite's whole numbers have a sign. Ours stay far below the limit.
fn as_signed(number: u64) -> i64 {
    i64::try_from(number).unwrap_or(i64::MAX)
}

/// None for a kind that a later version may have added.
fn read_record(row: &Row) -> Result<Option<Record>> {
    let Some(kind) = RecordKind::from_number(row.get(2)?) else { return Ok(None) };
    Ok(Some(Record { id: row.get::<_, i64>(0)?.unsigned_abs(), t: row.get(1)?, kind, bytes: row.get(3)? }))
}

fn read_incident(row: &Row) -> Result<Option<Incident>> {
    let Some(kind) = IncidentKind::from_number(row.get(1)?) else { return Ok(None) };
    Ok(Some(Incident { t: row.get(0)?, kind, count: row.get::<_, i64>(2)?.unsigned_abs() }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_moment_is_found_among_the_records() {
        let path = std::env::temp_dir().join(format!("firstbeep-session-{}.db", std::process::id()));
        let mut writer = Writer::open(&path).unwrap();
        let reader = Reader::open(&path).unwrap();
        assert_eq!(reader.id_before(5).unwrap(), 0);
        for t in [10, 20, 20, 30, 50] {
            let mut record = [Record { id: 0, t, kind: RecordKind::Telemetry, bytes: vec![] }];
            writer.commit(&mut record, Safety::Program).unwrap();
            if t == 30 {
                // Number 5 is missing.
                writer.skip_id();
            }
        }
        let found = [0, 10, 11, 20, 21, 30, 31, 50, 51].map(|t| reader.id_before(t).unwrap());
        assert_eq!(found, [0, 0, 1, 1, 3, 3, 4, 4, 6]);
        assert_eq!(reader.missing_ids().unwrap(), [(5, 5)]);
        for (t, bytes) in [(1, b"a"), (2, b"a"), (3, b"b")] {
            writer.keep_file("x", t, bytes).unwrap();
            assert_eq!(reader.kept_at("x").unwrap(), Some(if t == 3 { 3 } else { 1 }));
        }
        for end in ["", "-wal", "-shm"] {
            let _ = std::fs::remove_file(format!("{}{end}", path.display()));
        }
    }
}
