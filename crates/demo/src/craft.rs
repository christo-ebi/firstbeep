//! The spacecraft, and everything that crosses the link to it, with numbers as a
//! recorder would give them.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use firstbeep_core::commander::Commander;
use firstbeep_core::source::DataSource;
use firstbeep_link::{Record, RecordKind};
use firstbeep_sim::{Simulator, history};

/// Older records are forgotten. Two hours of telemetry.
const MOST_RECORDS: usize = 100_000;
/// Steps in which the hour before the demo is played, in seconds.
const STEP: f64 = 0.25;

/// Shared by all who command. The page has only one thread, so nobody waits.
#[derive(Clone)]
pub struct Shared(Arc<Mutex<Craft>>);

impl Shared {
    pub fn new(now: f64) -> Shared {
        Shared(Arc::new(Mutex::new(Craft::with_history(now))))
    }

    pub fn lock(&self) -> MutexGuard<'_, Craft> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

pub struct Craft {
    pub simulator: Simulator,
    commander: Commander,
    /// All that crossed the link, oldest first, with numbers without gaps.
    records: VecDeque<Record>,
    /// Number of the last record.
    pub last: u64,
    pub first_t: f64,
    pub now: f64,
    /// The recorder is gone, so nothing crosses the link.
    pub is_cut: bool,
}

fn nanoseconds(t: f64) -> i64 {
    (t * 1e9) as i64
}

impl Craft {
    fn with_history(now: f64) -> Craft {
        let end = now.floor();
        let begin = end - history::SECONDS;
        let mut craft = Craft {
            simulator: history::spacecraft(end),
            commander: Commander::new(),
            records: VecDeque::new(),
            last: 0,
            first_t: begin,
            now: begin,
            is_cut: false,
        };
        let mut commands = history::commands(end).peekable();
        for step in 0..=(history::SECONDS / STEP) as u32 {
            craft.now = begin + f64::from(step) * STEP;
            while let Some((_, line)) = commands.next_if(|(t, _)| *t <= craft.now) {
                // What the standard in use does not have is left out.
                let _ = craft.command(&line.text(), "");
            }
            craft.listen();
        }
        craft.now = now;
        craft
    }

    /// Lets time pass, and takes in what the spacecraft has sent meanwhile.
    pub fn pass(&mut self, now: f64) {
        self.now = now;
        if self.is_cut {
            // It goes on sending, but nobody hears it.
            let _ = self.simulator.receive(now);
        } else {
            self.listen();
        }
    }

    fn listen(&mut self) {
        for received in self.simulator.receive(self.now) {
            self.store(received.t, RecordKind::Telemetry, received.bytes);
        }
    }

    fn store(&mut self, t: f64, kind: RecordKind, bytes: Vec<u8>) {
        self.last += 1;
        self.records.push_back(Record { id: self.last, t: nanoseconds(t), kind, bytes });
        if self.records.len() > MOST_RECORDS {
            self.records.pop_front();
        }
    }

    /// Writes down something that does not cross the link.
    pub fn write(&mut self, kind: RecordKind, bytes: Vec<u8>) {
        self.store(self.now, kind, bytes);
    }

    /// Builds a command and sends it. `by` is recorded just before it.
    pub fn command(&mut self, line: &str, by: &str) -> Result<Vec<u8>, String> {
        let packet = self.commander.build(line, self.now)?;
        self.send(packet, by)
    }

    pub fn raw(&mut self, bytes: Vec<u8>, by: &str) -> Result<Vec<u8>, String> {
        let packet = self.commander.check(bytes)?;
        self.send(packet, by)
    }

    fn send(&mut self, packet: Vec<u8>, by: &str) -> Result<Vec<u8>, String> {
        if self.is_cut {
            return Err("The recorder is not running, so nothing can be sent".into());
        }
        if !by.is_empty() {
            self.write(RecordKind::By, by.as_bytes().to_vec());
        }
        self.write(RecordKind::Command, packet.clone());
        self.simulator.send(&packet, self.now);
        Ok(packet)
    }

    /// Records after number `after`, up to `until`, but no more than `count`.
    pub fn records(&self, after: u64, until: u64, count: usize) -> Vec<Record> {
        let first = self.records.front().map_or(0, |record| record.id);
        let skipped = (after + 1).saturating_sub(first) as usize;
        self.records.iter().skip(skipped).take_while(|record| record.id <= until).take(count).cloned().collect()
    }

    /// Number of the last record before a time.
    pub fn before(&self, t: f64) -> u64 {
        let later = self.records.partition_point(|record| record.t < nanoseconds(t));
        let first = self.records.front().map_or(1, |record| record.id);
        first + later as u64 - 1
    }

    pub fn bytes(&self) -> usize {
        self.records.iter().map(|record| record.bytes.len() + 24).sum()
    }
}
