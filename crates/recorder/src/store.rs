//! Writes records to the session, then passes them on. This is the only thread
//! that gives records their numbers, so everyone sees them in the same order.

use std::net::{SocketAddr, UdpSocket};
use std::sync::Arc;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::mpsc::{Receiver, TryRecvError};
use std::thread;
use std::time::{Duration, Instant};

use firstbeep_link::interface::Setup;
use firstbeep_link::protocol::{Notice, Status, VERSION, records_message};
use firstbeep_link::record::now;
use firstbeep_link::session::Safety;
use firstbeep_link::{Incident, IncidentKind, Record, RecordKind};
use rtrb::{Consumer, Producer};

use crate::counters::Counters;
use crate::receive::Arrival;
use crate::recording::Recording;
use crate::say::say;
use crate::serve::Listener;

/// Most records in one commit, so that a command never waits long.
const BATCH: usize = 1_000;
const STATUS_EVERY: Duration = Duration::from_secs(1);
/// Shortest time between two commits. Each writes whole pages, so with many
/// packets it is better to write several at once.
const COMMIT_EVERY: Duration = Duration::from_micros(500);

/// What others ask of the store.
pub enum Order {
    /// A server that wants to be told about records.
    Join(Listener),
    Send {
        listener: u64,
        tag: u64,
        bytes: Vec<u8>,
    },
    Keep {
        name: String,
        bytes: Vec<u8>,
    },
    /// Something that did not cross the link.
    Write {
        kind: RecordKind,
        bytes: Vec<u8>,
    },
    /// End the session and start a new one in this folder.
    StartNew {
        listener: u64,
        tag: u64,
        folder: String,
    },
    /// End the session, and store nothing until a new one is started.
    StopRecording {
        listener: u64,
        tag: u64,
    },
    /// Close the session and end the program.
    Stop,
}

pub struct Parts {
    pub recording: Recording,
    pub queue: Consumer<Arrival>,
    /// Takes buffers back to where they are filled.
    pub empty: Producer<Vec<u8>>,
    pub orders: Receiver<Order>,
    pub commands: UdpSocket,
    pub spacecraft: SocketAddr,
    /// The same, for people.
    pub link: Setup,
}

pub struct Store {
    parts: Parts,
    counters: Arc<Counters>,
    listeners: Vec<Listener>,
    batch: Vec<Record>,
    /// The last record that should have been stored was.
    can_store: bool,
    /// Records that could not be stored since the last that could.
    not_stored: u64,
    /// Losses that are noted in the session.
    noted: [u64; 2],
    last_status: Instant,
    last_commit: Instant,
}

impl Store {
    pub fn new(parts: Parts, counters: Arc<Counters>) -> Store {
        Store {
            parts,
            counters,
            listeners: vec![],
            batch: vec![],
            can_store: true,
            not_stored: 0,
            noted: [0; 2],
            last_status: Instant::now(),
            last_commit: Instant::now(),
        }
    }

    pub fn run(mut self) -> Result<(), String> {
        let before = self.parts.recording.writer.next_id() - 1;
        self.note(IncidentKind::Started, before);
        loop {
            let mut is_idle = !self.store_arrivals();
            match self.parts.orders.try_recv() {
                Ok(Order::Stop) => break,
                Ok(order) => {
                    self.carry_out(order);
                    is_idle = false;
                }
                Err(TryRecvError::Empty) => {}
                Err(TryRecvError::Disconnected) => return Err("nobody is left to serve".into()),
            }
            if self.last_status.elapsed() >= STATUS_EVERY {
                self.last_status = Instant::now();
                if self.parts.recording.is_gone() {
                    self.replace_removed();
                }
                self.note_losses();
                self.tell_status();
                if self.counters.journal_is_long.swap(false, Relaxed)
                    && let Err(problem) = self.parts.recording.writer.restart_journal()
                {
                    say!("The journal could not be started again: {problem}");
                }
            }
            if is_idle {
                // Whoever has work for this thread wakes it.
                thread::park_timeout(STATUS_EVERY);
            }
        }
        // What is queued by now. More may never stop arriving.
        for _ in 0..=self.parts.queue.slots() / BATCH {
            self.store_arrivals();
        }
        self.note_losses();
        self.parts.recording.close();
        // If this fails, nothing is lost: the journal next to the file has it.
        self.parts.recording.writer.finish().map_err(|problem| problem.to_string())
    }

    /// Stores what has arrived and passes it on. Returns whether there was any.
    fn store_arrivals(&mut self) -> bool {
        if self.parts.queue.is_empty() {
            return false;
        }
        thread::sleep(COMMIT_EVERY.saturating_sub(self.last_commit.elapsed()));
        self.last_commit = Instant::now();
        while self.batch.len() < BATCH {
            let Ok(Arrival { t, bytes }) = self.parts.queue.pop() else { break };
            self.batch.push(Record { id: 0, t, kind: RecordKind::Telemetry, bytes });
        }
        let mut batch = std::mem::take(&mut self.batch);
        self.write(&mut batch, Safety::Program);
        self.publish(&batch);
        for record in batch.drain(..) {
            // If there is no room, the buffer is simply given up.
            let _ = self.parts.empty.push(record.bytes);
        }
        self.batch = batch;
        true
    }

    /// Stores records. If that fails they still get numbers, so that telemetry
    /// and commanding go on. Everyone is told that nothing is recorded.
    fn write(&mut self, records: &mut [Record], safety: Safety) {
        let count = records.len() as u64;
        if self.parts.recording.is_stopped {
            return self.leave_out(records);
        }
        match self.parts.recording.writer.commit(records, safety) {
            Ok(()) => {
                self.counters.stored.add(count);
                if !std::mem::replace(&mut self.can_store, true) {
                    self.parts.recording.writer.be_patient(true);
                    let lost = std::mem::take(&mut self.not_stored);
                    self.note(IncidentKind::NotStored, lost);
                    self.tell_status();
                }
            }
            Err(problem) => {
                self.leave_out(records);
                self.not_stored += count;
                if std::mem::replace(&mut self.can_store, false) {
                    // Live telemetry waits behind each attempt. So the next ones are short.
                    self.parts.recording.writer.be_patient(false);
                    say!("NOT RECORDING: {problem}");
                    self.tell_status();
                }
            }
        }
    }

    /// Gives numbers to records that are shown but not stored.
    fn leave_out(&mut self, records: &mut [Record]) {
        records.iter_mut().for_each(|record| record.id = self.parts.recording.writer.skip_id());
    }

    fn carry_out(&mut self, order: Order) {
        match order {
            Order::Join(listener) => {
                listener.tell(self.welcome().to_bytes().into());
                listener.tell(Notice::Status(self.status()).to_bytes().into());
                self.listeners.push(listener);
            }
            Order::Send { listener, tag, bytes } => self.send(listener, tag, bytes),
            Order::Keep { name, bytes } => {
                if let Err(problem) = self.parts.recording.writer.keep_file(&name, now(), &bytes) {
                    say!("{name} could not be kept: {problem}");
                }
            }
            Order::Write { kind, bytes } => {
                let mut records = [Record { id: 0, t: now(), kind, bytes }];
                self.write(&mut records, Safety::Program);
                self.publish(&records);
            }
            Order::StartNew { listener, tag, folder } => {
                let result = self.start_new(&folder);
                self.answer(listener, &Notice::Done { tag, result });
            }
            Order::StopRecording { listener, tag } => {
                self.note_losses();
                self.parts.recording.close();
                self.tell_status();
                self.answer(listener, &Notice::Done { tag, result: Ok(()) });
            }
            Order::Stop => {}
        }
    }

    fn welcome(&self) -> Notice {
        let writer = &self.parts.recording.writer;
        Notice::Welcome {
            version: VERSION,
            path: writer.path().to_string_lossy().into_owned(),
            next: writer.next_id(),
            links: vec![self.parts.link.clone()],
        }
    }

    /// Everything that arrived before belongs to the old session, and everything
    /// after it to the new one.
    fn start_new(&mut self, folder: &str) -> Result<(), String> {
        self.note_losses();
        self.parts.recording.start_new(folder)?;
        (self.can_store, self.not_stored) = (true, 0);
        say!("Recording to {}", self.parts.recording.writer.path().display());
        self.tell_all(self.welcome().to_bytes());
        self.tell_status();
        Ok(())
    }

    /// The recording was removed while it was written. What was in it is lost, but the rest
    /// must not be lost too, and people have to hear of it.
    fn replace_removed(&mut self) {
        let writer = &self.parts.recording.writer;
        let (path, count) = (writer.path().display().to_string(), writer.next_id() - 1);
        say!("{path} was removed while it was written");
        if let Err(problem) = self.start_new("") {
            if std::mem::replace(&mut self.can_store, false) {
                say!("NOT RECORDING: {problem}");
            }
            return;
        }
        let text =
            format!("The recording {path} was removed while it was written, with {count} records. A new one has begun");
        let mut records = [Record { id: 0, t: now(), kind: RecordKind::Note, bytes: text.into_bytes() }];
        self.write(&mut records, Safety::Program);
        self.publish(&records);
    }

    /// Stores a command, sends it, and answers whoever asked.
    fn send(&mut self, listener: u64, tag: u64, bytes: Vec<u8>) {
        let mut records = [Record { id: 0, t: now(), kind: RecordKind::Command, bytes }];
        self.write(&mut records, Safety::Power);
        let [record] = &records;
        let sent = self.parts.commands.send_to(&record.bytes, self.parts.spacecraft);
        let result = match sent {
            Ok(_) => Ok(record.id),
            Err(problem) => {
                self.note(IncidentKind::NotSent, record.id);
                Err(problem.to_string())
            }
        };
        self.publish(&records);
        self.answer(listener, &Notice::Sent { tag, result });
    }

    /// Tells only the one who asked.
    fn answer(&self, listener: u64, notice: &Notice) {
        let answer: Arc<[u8]> = notice.to_bytes().into();
        self.listeners.iter().filter(|l| l.id == listener).for_each(|l| {
            l.tell(answer.clone());
        });
    }

    fn publish(&mut self, records: &[Record]) {
        if !self.listeners.is_empty() {
            self.tell_all(records_message(records));
        }
    }

    /// Tells every listener. One that has fallen too far behind is dropped: it
    /// can connect again and read from the session what it missed.
    fn tell_all(&mut self, message: Vec<u8>) {
        let message: Arc<[u8]> = message.into();
        self.listeners.retain(|listener| listener.tell(message.clone()));
    }

    fn status(&self) -> Status {
        let c = &self.counters;
        let is_stopped = self.parts.recording.is_stopped;
        Status {
            is_recording: self.can_store && !is_stopped && !c.disk_fails.load(Relaxed),
            is_stopped,
            received: c.received.get(),
            stored: c.stored.get(),
            lost: c.dropped_by_system.get() + c.dropped_by_queue.get(),
            strangers: c.strangers.get(),
        }
    }

    fn tell_status(&mut self) {
        let status = Notice::Status(self.status());
        self.tell_all(status.to_bytes());
    }

    /// Notes in the session what was lost before it got here.
    fn note_losses(&mut self) {
        let now = [self.counters.dropped_by_system.get(), self.counters.dropped_by_queue.get()];
        let before = std::mem::replace(&mut self.noted, now);
        let kinds = [IncidentKind::DroppedBySystem, IncidentKind::DroppedByQueue];
        for ((kind, now), before) in kinds.into_iter().zip(now).zip(before) {
            if now > before {
                self.note(kind, now - before);
            }
        }
    }

    fn note(&mut self, kind: IncidentKind, count: u64) {
        if self.parts.recording.is_stopped {
            return;
        }
        let incident = Incident { t: now(), kind, count };
        if let Err(problem) = self.parts.recording.writer.note(&incident) {
            say!("{} ({problem})", kind.text(count));
        }
    }
}
