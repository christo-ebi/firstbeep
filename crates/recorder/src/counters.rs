//! Counts that the threads share without waiting for each other.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};

#[derive(Default)]
pub struct Counters {
    pub received: Count,
    pub strangers: Count,
    pub dropped_by_system: Count,
    pub dropped_by_queue: Count,
    pub stored: Count,
    /// Writing to the disk itself fails, although the system accepts the data.
    pub disk_fails: AtomicBool,
    /// The journal is long and has just been tidied, so the store should start
    /// it again.
    pub journal_is_long: AtomicBool,
}

#[derive(Default)]
pub struct Count(AtomicU64);

impl Count {
    pub fn add(&self, more: u64) {
        self.0.fetch_add(more, Relaxed);
    }

    pub fn get(&self) -> u64 {
        self.0.load(Relaxed)
    }
}
