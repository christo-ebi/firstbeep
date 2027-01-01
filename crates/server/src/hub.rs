//! What all connections share: the present session, the screens, and the
//! commander.
//!
//! Everything goes through one lock that is only held for a moment: nothing in
//! it waits for the network or the disk.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use firstbeep_core::commander::Commander;
use firstbeep_core::mission::{Mission, install};
use firstbeep_core::run::TestLine;
use firstbeep_link::interface::{Interface, Setup};
use firstbeep_link::protocol::{Request, Status, records_message};
use firstbeep_link::record::{now, seconds};
use firstbeep_link::web::{State, ToScreen};
use firstbeep_link::{Record, RecordKind, folder};
use tokio::sync::{mpsc, oneshot};

use crate::control;
use crate::interfaces::{networks, wanted};
use crate::link_start::LinkStart;
use crate::runner::Desk;
use crate::tests::Tests;

/// Messages that may wait for a slow screen. It is dropped if there are more,
/// and reads what it missed when it connects again.
const WAITING: usize = 2_048;

/// A message, packed once for all screens.
pub type Message = axum::body::Bytes;

pub struct Hub {
    pub mission: &'static Mission,
    /// The mission file and the procedures.
    pub mission_text: String,
    /// The file that says what the Bench page shows, as it was last read or
    /// written. Held while anything in the folder of the mission is changed.
    bench: Mutex<String>,
    /// Where recordings go unless a person chose another folder.
    pub usual: PathBuf,
    pub tests: Tests,
    pub desk: Desk,
    pub control: control::Desk,
    shared: Mutex<Shared>,
}

struct Shared {
    /// The session being recorded, once the recorder has told.
    session: Option<PathBuf>,
    /// Number of the last record.
    last: u64,
    status: Option<Status>,
    /// What the recorder listens on, and when something last arrived.
    links: Vec<Setup>,
    heard: i64,
    screens: Vec<Screen>,
    next_screen: u64,
    /// The way to the recorder, while it is connected.
    recorder: Option<Sender<Request>>,
    commander: Commander,
    link_start: LinkStart,
    /// What the recorder was asked for and has not answered yet.
    asked: HashMap<u64, oneshot::Sender<Result<(), String>>>,
    next_tag: u64,
}

/// The way to a screen, for as long as it is connected.
pub type WayIn = mpsc::WeakSender<Message>;

struct Screen {
    id: u64,
    queue: mpsc::Sender<Message>,
}

/// A screen's place among the others. It is removed when this is dropped.
pub struct Seat {
    pub messages: mpsc::Receiver<Message>,
    pub session: PathBuf,
    /// Records up to this number have to be read from the session. Later ones
    /// come as messages.
    pub last: u64,
    pub way_in: WayIn,
    id: u64,
    hub: Arc<Hub>,
}

impl Drop for Seat {
    fn drop(&mut self) {
        self.hub.lock().screens.retain(|screen| screen.id != self.id);
    }
}

impl Hub {
    pub fn new(mission: &'static Mission, mission_text: String, bench: String, usual: PathBuf, tests: Tests) -> Hub {
        let shared = Shared {
            session: None,
            last: 0,
            status: None,
            links: vec![],
            heard: 0,
            screens: vec![],
            next_screen: 0,
            recorder: None,
            commander: Commander::new(),
            link_start: LinkStart::new(),
            asked: HashMap::new(),
            next_tag: 0,
        };
        Hub {
            mission,
            mission_text,
            bench: Mutex::new(bench),
            usual,
            tests,
            desk: Desk::default(),
            control: control::Desk::default(),
            shared: Mutex::new(shared),
        }
    }

    fn lock(&self) -> MutexGuard<'_, Shared> {
        self.shared.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// What the Bench page shows.
    pub fn bench(&self) -> MutexGuard<'_, String> {
        self.bench.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn tell_screens(&self, message: &ToScreen) {
        self.lock().tell_all(message.to_bytes().into());
    }

    // ---- from the recorder

    /// The recorder is connected. Later records come through [`Hub::pass_on`].
    /// `last_command` is the last command of the session.
    pub fn connected(&self, session: PathBuf, last: u64, recorder: Sender<Request>, last_command: Option<&[u8]>) {
        let mut shared = self.lock();
        let is_same = shared.session.as_ref() == Some(&session);
        // Numbers mean something else in another session, and records may have
        // been missed in this one. Screens join again and read them.
        if !is_same || shared.last != last {
            shared.screens.clear();
        }
        if let Some(packet) = last_command {
            shared.commander.follow(packet);
        }
        (shared.session, shared.last, shared.recorder) = (Some(session), last, Some(recorder));
        shared.tell_state();
    }

    pub fn listens_on(&self, links: Vec<Setup>) {
        self.lock().links = links;
    }

    pub fn disconnected(&self) {
        let mut shared = self.lock();
        shared.links.clear();
        (shared.recorder, shared.status) = (None, None);
        // Whoever waits for an answer is told that none will come.
        shared.asked.clear();
        shared.tell_state();
    }

    pub fn pass_on(&self, records: &[Record]) {
        let mut shared = self.lock();
        if let Some(last) = records.last() {
            shared.last = last.id;
        }
        if let Some(command) = records.iter().rfind(|record| record.kind == RecordKind::Command) {
            shared.commander.follow(&command.bytes);
        }
        if let Some(arrived) = records.iter().rfind(|record| record.kind == RecordKind::Telemetry) {
            shared.heard = arrived.t;
            shared.link_start.hear();
        }
        if !shared.screens.is_empty() {
            shared.tell_all(records_message(records).into());
        }
    }

    pub fn status_changed(&self, status: Status) {
        self.lock().status = Some(status);
    }

    /// The recorder has done what it was asked for, or not.
    pub fn done(&self, tag: u64, result: Result<(), String>) {
        if let Some(asker) = self.lock().asked.remove(&tag) {
            let _ = asker.send(result);
        }
    }

    // ---- for recordings

    /// The session being recorded, or the last one.
    pub fn present(&self) -> Option<PathBuf> {
        self.lock().session.clone()
    }

    /// Where recordings are. The recorder decides, because a folder can be gone.
    pub fn folder(&self) -> PathBuf {
        let present = self.present();
        present.as_deref().and_then(Path::parent).map_or_else(|| folder::chosen(&self.usual), Path::to_owned)
    }

    /// Asks the recorder for a change of the recording, and waits for its answer.
    pub async fn ask_recorder(&self, request: impl FnOnce(u64) -> Request) -> Result<(), String> {
        if self.tests.is_running() {
            return Err("A test is running, and its evidence belongs into one recording. Stop it first".into());
        }
        if let Some(running) = self.desk.running() {
            return Err(format!("The {running} is running, and belongs into one recording. Stop it first"));
        }
        let answer = {
            let mut shared = self.lock();
            let recorder = shared.recorder.clone().ok_or("The recorder is not running")?;
            shared.next_tag += 1;
            let tag = shared.next_tag;
            let (asker, answer) = oneshot::channel();
            shared.asked.insert(tag, asker);
            let _ = recorder.send(request(tag));
            answer
        };
        answer.await.unwrap_or_else(|_| Err("The recorder has just stopped".into()))
    }

    /// Keeps a file with the present session.
    pub fn keep(&self, name: &str, bytes: Vec<u8>) {
        if let Some(recorder) = &self.lock().recorder {
            let _ = recorder.send(Request::Keep { name: name.into(), bytes });
        }
    }

    // ---- for the screens

    /// Tells every screen how things are, and starts the link again if the
    /// spacecraft is silent. Called once a second.
    pub fn tick(&self) {
        let is_due = {
            let mut shared = self.lock();
            shared.tell_state();
            let can_start =
                self.mission.link.as_ref().is_some_and(|link| link.starts_again && !link.on_start.is_empty());
            can_start && shared.recorder.is_some() && shared.link_start.is_due()
        };
        if !self.lock().screens.is_empty() {
            self.tell_screens(&ToScreen::Interfaces(self.interfaces()));
        }
        if is_due {
            println!("The spacecraft is silent, so the link is started again");
            self.start_link();
        }
    }

    pub fn state(&self) -> State {
        self.lock().state()
    }

    /// What is listened on, and how that goes.
    pub fn interfaces(&self) -> Vec<Interface> {
        let (links, status, heard) = {
            let shared = self.lock();
            (shared.links.clone(), shared.status.unwrap_or_default(), shared.heard)
        };
        let describe = |setup: Setup| Interface {
            networks: networks(&setup),
            received: status.received,
            lost: status.lost,
            strangers: status.strangers,
            heard,
            wanted: wanted(&setup, self.mission.link.as_ref()),
            setup,
        };
        links.into_iter().map(describe).collect()
    }

    /// Takes a seat. None if there is no session yet.
    pub fn join(self: &Arc<Self>) -> Option<Seat> {
        let mut shared = self.lock();
        let session = shared.session.clone()?;
        let (queue, messages) = mpsc::channel(WAITING);
        let way_in = queue.downgrade();
        shared.next_screen += 1;
        let id = shared.next_screen;
        shared.screens.push(Screen { id, queue });
        Some(Seat { messages, session, last: shared.last, way_in, id, hub: self.clone() })
    }

    /// Builds a command and passes it to the recorder. Returns the packet.
    pub fn command(&self, line: &str, by: &str) -> Result<Vec<u8>, String> {
        self.send(by, |commander| commander.build(line, seconds(now())))
    }

    pub fn raw(&self, bytes: Vec<u8>, by: &str) -> Result<Vec<u8>, String> {
        self.send(by, |commander| commander.check(bytes))
    }

    /// `by` says who sends it, and is recorded just before it.
    fn send(&self, by: &str, build: impl FnOnce(&mut Commander) -> Result<Vec<u8>, String>) -> Result<Vec<u8>, String> {
        // Any thread can carry this out, and each has to know the mission.
        install(self.mission);
        let mut shared = self.lock();
        let recorder = shared.recorder.clone().ok_or("The recorder is not running, so nothing can be sent")?;
        let packet = build(&mut shared.commander)?;
        // Within the lock, so that packets leave in the order of their counts, and
        // nothing comes between a command and its sender.
        if !by.is_empty() {
            let _ = recorder.send(Request::Write { kind: RecordKind::By, bytes: by.as_bytes().to_vec() });
        }
        let request = Request::Send { tag: 0, bytes: packet.clone() };
        recorder.send(request).map_err(|_| "The recorder has just stopped".to_string())?;
        Ok(packet)
    }

    /// Writes a note into the session. Like a command, it comes right after who
    /// wrote it.
    pub fn note(&self, bytes: Vec<u8>, by: &str) {
        if let Some(recorder) = &self.lock().recorder {
            if !by.is_empty() {
                let _ = recorder.send(Request::Write { kind: RecordKind::By, bytes: by.as_bytes().to_vec() });
            }
            let _ = recorder.send(Request::Write { kind: RecordKind::Note, bytes });
        }
    }

    /// Sends the packets that start the link, as the mission file lists them.
    pub fn start_link(&self) {
        let Some(recorder) = self.lock().recorder.clone() else { return };
        for bytes in self.mission.link.iter().flat_map(|link| &link.on_start) {
            let by = b"FirstBeep, to start the link".to_vec();
            let _ = recorder.send(Request::Write { kind: RecordKind::By, bytes: by });
            let _ = recorder.send(Request::Send { tag: 0, bytes: bytes.clone() });
        }
    }

    /// Writes a line about a test into the session.
    pub fn test_line(&self, line: &TestLine) {
        self.write(RecordKind::Test, line.to_bytes());
    }

    /// Writes something into the session that does not cross the link.
    pub fn write(&self, kind: RecordKind, bytes: Vec<u8>) {
        if let Some(recorder) = &self.lock().recorder {
            let _ = recorder.send(Request::Write { kind, bytes });
        }
    }
}

impl Shared {
    fn state(&self) -> State {
        let status = self.status.unwrap_or_default();
        State {
            clock: now(),
            has_recorder: self.recorder.is_some(),
            is_recording: status.is_recording,
            is_stopped: status.is_stopped,
            lost: status.lost,
            strangers: status.strangers,
        }
    }

    fn tell_state(&mut self) {
        let state = ToScreen::State(self.state()).to_bytes();
        self.tell_all(state.into());
    }

    fn tell_all(&mut self, message: Message) {
        self.screens.retain(|screen| screen.queue.try_send(message.clone()).is_ok());
    }
}
