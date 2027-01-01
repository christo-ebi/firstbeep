//! Brings the session safely onto the disk. This can take a while, so it has a
//! thread of its own and holds nobody up.

use std::path::Path;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::mpsc::Receiver;
use std::thread;
use std::time::{Duration, Instant};

use firstbeep_link::session::Syncer;

use crate::counters::Counters;
use crate::recording::Change;
use crate::say::say;

/// A loss of power loses at most what arrived in this time.
const EVERY: Duration = Duration::from_millis(100);
/// How often the journal is moved into the database.
const TIDY_EVERY: Duration = Duration::from_secs(10);
/// Bytes of journal from which on it is started again.
const LONG: u64 = 16 * 1024 * 1024;

pub fn run(session: &Path, changes: &Receiver<Change>, counters: &Counters) -> Result<(), String> {
    let mut syncer = Syncer::open(session)?;
    let mut done = 0;
    let mut tidied = Instant::now();
    loop {
        thread::sleep(EVERY);
        while let Ok(Change { session, before }) = changes.try_recv() {
            if let Err(problem) = syncer.sync() {
                say!("The disk fails: {problem}");
            }
            syncer = Syncer::open(&session)?;
            // Without waiting for readers, because the new session needs care too.
            // If one is there, the journal next to the file still has everything.
            let _ = before.restart_journal();
        }
        let stored = counters.stored.get();
        if stored == done {
            continue;
        }
        done = stored;
        let result = syncer.sync();
        counters.disk_fails.store(result.is_err(), Relaxed);
        if let Err(problem) = result {
            say!("The disk fails: {problem}");
        }
        if tidied.elapsed() >= TIDY_EVERY {
            tidied = Instant::now();
            match syncer.tidy() {
                Ok(()) => counters.journal_is_long.store(syncer.journal_size() > LONG, Relaxed),
                Err(problem) => say!("The journal could not be tidied: {problem}"),
            }
        }
    }
}
