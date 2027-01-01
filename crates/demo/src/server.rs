//! The connections, and what screens ask for. The counterpart of `hub`, `screen`
//! and `listen` in the real server, for one visitor.

use std::mem::take;

use firstbeep_core::mission::standard;
use firstbeep_core::proto::Standard;
use firstbeep_core::run::{Action, TestLine};
use firstbeep_link::RecordKind;
use firstbeep_link::interface::{Interface, Network, Setup};
use firstbeep_link::web::{FromScreen, MOST_IN_A_PART, State, ToScreen, VERSION, Welcome};

use crate::craft::Shared;
use crate::desk::Desk;
use crate::people::{People, YOU};
use crate::requests::Files;
use crate::scenarios::Trouble;
use crate::shelf::Recording;
use crate::stage::Stage;
use crate::trial::{Trial, Wish};

/// Name of the session, as if it were a file.
pub const SESSION: &str = "demo.db";
/// What is older than this is only sent when asked for, in seconds.
const RECENT: f64 = 120.0;
/// Tags what is said to nobody in particular. Screens show it as a message.
const TO_ALL: u64 = u64::MAX;

const MISSION: &str = concat!(
    include_str!("../../../missions/demo/mission.kdl"),
    include_str!("../../../missions/demo/tests/procedures.kdl")
);

/// The mission file, as it would be for the standard in use.
fn mission_text() -> String {
    let name = |standard: Standard| format!("standard=\"{}\"", standard.key());
    MISSION.replacen(&name(Standard::Pus), &name(standard()), 1)
}

/// A message for a screen.
pub struct Post {
    pub to: u32,
    pub bytes: Vec<u8>,
    /// How long the network takes for it, in seconds.
    pub delay: f64,
}

pub(crate) struct Screen {
    number: u32,
    /// The recording that it shows. None for the present.
    past: Option<usize>,
    has_joined: bool,
}

pub struct Server {
    pub(crate) craft: Shared,
    pub(crate) desk: Desk,
    pub(crate) files: Files,
    pub(crate) shelf: Vec<Recording>,
    /// The list of tests, as `firstbeep-script --list` writes it.
    pub(crate) tests: String,
    pub(crate) people: People,
    trial: Option<Trial>,
    pub(crate) screens: Vec<Screen>,
    outbox: Vec<Post>,
    pub(crate) stage: Stage,
    /// A person wants nothing to be recorded.
    pub(crate) is_stopped: bool,
    /// Last record that screens have got.
    told: u64,
    /// When screens were last told how things are.
    spoke: f64,
    pub(crate) now: f64,
}

impl Server {
    /// `files` are what an earlier visit has changed, see [`Files`].
    pub fn new(now: f64, files: &str, tests: String) -> Server {
        let craft = Shared::new(now);
        let files = Files::new(files);
        let desk = Desk::new(craft.clone(), files.alerts());
        let told = craft.lock().last;
        Server {
            craft,
            desk,
            files,
            shelf: vec![],
            tests,
            people: People::new(),
            trial: None,
            screens: vec![],
            outbox: vec![],
            stage: Stage::default(),
            is_stopped: false,
            told,
            spoke: now,
            now,
        }
    }

    pub fn add_recording(&mut self, packed: &[u8]) -> std::io::Result<()> {
        self.shelf.push(Recording::read(packed)?);
        Ok(())
    }

    /// Messages that are to be delivered, oldest first.
    pub fn take_outbox(&mut self) -> Vec<Post> {
        take(&mut self.outbox)
    }

    /// What was changed since this was last asked, to be kept in the browser.
    pub fn take_files(&mut self) -> Option<String> {
        self.files.take_changes()
    }

    // ---- connections

    /// False if the server cannot be reached.
    pub fn is_reachable(&self) -> bool {
        !matches!(self.stage.trouble(), Some(Trouble::NoConnection { .. }))
    }

    pub fn close(&mut self, number: u32) {
        self.screens.retain(|screen| screen.number != number);
    }

    pub fn take(&mut self, number: u32, bytes: &[u8], now: f64) {
        self.now = now;
        let Ok(message) = FromScreen::read(bytes) else { return };
        match message {
            FromScreen::Join { session, after, .. } => self.join(number, &session, after),
            FromScreen::Open { session, .. } => self.open(number, &session),
            FromScreen::Ping { stamp, .. } => {
                let clock = (now * 1e9) as i64;
                self.post(number, &ToScreen::Pong { stamp, clock });
            }
            FromScreen::More { after, until, count } => {
                let count = count.min(MOST_IN_A_PART) as usize;
                let past = self.screens.iter().find(|screen| screen.number == number).and_then(|screen| screen.past);
                let records = match past.and_then(|at| self.shelf.get(at)) {
                    Some(recording) => recording.records(after, until, count),
                    None => self.craft.lock().records(after, until, count),
                };
                self.post(number, &ToScreen::Older(records));
            }
            message if self.screens.iter().any(|screen| screen.number == number && screen.past.is_none()) => {
                if let Some((tag, result)) = self.carry_out(message) {
                    self.post(number, &ToScreen::Answer { tag, result });
                }
            }
            // Nothing can be changed in the past.
            _ => {}
        }
        // What came of it is not kept waiting for the next tick.
        self.publish();
    }

    fn post(&mut self, to: u32, message: &ToScreen) {
        let delay = match self.stage.trouble() {
            Some(Trouble::SlowNetwork { delay, .. }) => delay,
            _ => 0.0,
        };
        self.outbox.push(Post { to, bytes: message.to_bytes(), delay });
    }

    pub(crate) fn post_all(&mut self, message: &ToScreen) {
        let live: Vec<u32> =
            self.screens.iter().filter(|s| s.has_joined && s.past.is_none()).map(|s| s.number).collect();
        live.into_iter().for_each(|number| self.post(number, message));
    }

    /// Shows a message on every screen.
    pub fn say(&mut self, text: &str) {
        self.post_all(&ToScreen::Answer { tag: TO_ALL, result: Err(text.into()) });
    }

    fn join(&mut self, number: u32, session: &str, after: u64) {
        self.publish();
        let (last, recent) = {
            let craft = self.craft.lock();
            (craft.last, craft.before(self.now - RECENT))
        };
        // Whoever was here before goes on where they were.
        let shown_after = if session == SESSION { after.min(last) } else { 0 };
        let pushed_after = recent.max(shown_after);
        self.screens.push(Screen { number, past: None, has_joined: true });
        let welcome = Welcome {
            version: VERSION,
            session: SESSION.into(),
            mission: mission_text(),
            bench: self.files.bench().into(),
            shown_after,
            pushed_after,
            last,
            clock: (self.now * 1e9) as i64,
            can_command: self.people.you_have_control(),
            me: YOU,
            can_take: true,
            control: self.people.state(),
            user: String::new(),
            role: String::new(),
            is_past: false,
        };
        self.post(number, &ToScreen::Welcome(welcome));
        let records = self.craft.lock().records(pushed_after, last, usize::MAX);
        self.post(number, &ToScreen::Records(records));
        self.post(number, &ToScreen::Alerts(self.desk.alerts()));
        self.post(number, &ToScreen::Interfaces(self.interfaces()));
        self.post(number, &ToScreen::State(self.state()));
    }

    fn open(&mut self, number: u32, session: &str) {
        let Some(at) = self.shelf.iter().position(|recording| recording.name() == session) else {
            return self.post(number, &ToScreen::Problem(format!("There is no recording \"{session}\"")));
        };
        self.screens.push(Screen { number, past: Some(at), has_joined: true });
        if let Some(welcome) = self.shelf.get(at).map(|recording| recording.welcome.clone()) {
            self.post(number, &ToScreen::Welcome(welcome));
        }
    }

    // ---- what screens want

    fn carry_out(&mut self, message: FromScreen) -> Option<(u64, Result<Vec<u8>, String>)> {
        if let FromScreen::Control { tag, wish } = message {
            return self.change_control(wish).err().map(|why| (tag, Err(why)));
        }
        if !self.people.you_have_control() {
            let refused = || Err("Ben has control".into());
            return match message {
                FromScreen::Command { tag, .. }
                | FromScreen::Raw { tag, .. }
                | FromScreen::RunTest { tag, .. }
                | FromScreen::Act { tag, .. } => Some((tag, refused())),
                _ => None,
            };
        }
        match message {
            FromScreen::Command { tag, line, .. } => return Some((tag, self.craft.lock().command(&line, ""))),
            FromScreen::Raw { tag, bytes, .. } => return Some((tag, self.craft.lock().raw(bytes, ""))),
            FromScreen::Note { bytes } => self.craft.lock().write(RecordKind::Note, bytes),
            FromScreen::RunTest { tag, file, test, .. } => {
                return self.start_test(&file, &test).err().map(|why| (tag, Err(why)));
            }
            FromScreen::StopTest => self.trial.iter_mut().for_each(Trial::stop),
            FromScreen::Act { tag, action, .. } => {
                return self.act(&action).err().map(|why| (tag, Err(why)));
            }
            _ => {}
        }
        None
    }

    fn act(&mut self, action: &str) -> Result<(), String> {
        let action = Action::read(action).ok_or("The page is of another version. Reload it")?;
        let is_start =
            matches!(action, Action::StartQueue { .. } | Action::StartProcedure(_) | Action::StartSheet { .. });
        if is_start && self.trial.is_some() {
            return Err("A test is running. Stop it first, or wait".into());
        }
        if self.desk.act(action, "", self.now)? {
            self.alerts_changed();
        }
        Ok(())
    }

    fn alerts_changed(&mut self) {
        self.files.keep_alerts(self.desk.saved_alerts());
        self.post_all(&ToScreen::Alerts(self.desk.alerts()));
    }

    fn start_test(&mut self, file: &str, test: &str) -> Result<(), String> {
        if self.trial.is_some() {
            return Err("Another test is running. Stop it first, or wait".into());
        }
        if let Some(running) = self.desk.running() {
            return Err(format!("The {running} is running. Stop it first, or wait"));
        }
        let (trial, started) = Trial::new(&self.tests, file, test, "")?;
        self.trial = Some(trial);
        self.log_test(&started);
        Ok(())
    }

    fn log_test(&self, line: &TestLine) {
        self.craft.lock().write(RecordKind::Test, line.to_bytes());
    }

    fn change_control(&mut self, wish: firstbeep_link::control::Wish) -> Result<(), String> {
        let note = self.people.carry_out(wish, self.now)?;
        self.control_changed(note);
        Ok(())
    }

    pub(crate) fn control_changed(&mut self, note: Option<String>) {
        note.iter().for_each(|note| self.note(note));
        self.post_all(&ToScreen::Control(self.people.state()));
    }

    pub(crate) fn note(&self, text: &str) {
        self.craft.lock().write(RecordKind::Note, format!("\n{text}").into_bytes());
    }

    // ---- as time passes

    /// Called about ten times a second.
    pub fn tick(&mut self, now: f64) {
        self.now = now;
        self.go_on_playing();
        self.craft.lock().pass(now);
        if self.desk.poll(now) {
            self.alerts_changed();
        }
        self.go_on_testing();
        let happened = self.people.pass(now);
        if let Some(line) = happened.command {
            let _ = self.craft.lock().command(line, "Ben");
        }
        if happened.has_changed {
            self.control_changed(happened.note);
        }
        if now - self.spoke >= 1.0 {
            self.spoke = now;
            self.post_all(&ToScreen::Interfaces(self.interfaces()));
            self.post_all(&ToScreen::State(self.state()));
        }
        self.publish();
    }

    /// Passes on what was recorded since the last time.
    fn publish(&mut self) {
        let records = self.craft.lock().records(self.told, u64::MAX, usize::MAX);
        if let Some(last) = records.last() {
            self.told = last.id;
            self.post_all(&ToScreen::Records(records));
        }
    }

    fn go_on_testing(&mut self) {
        while let Some(wish) = self.trial.as_mut().and_then(|trial| trial.poll(&self.desk.ground, self.now)) {
            match wish {
                Wish::Tell(line) => self.log_test(&line),
                Wish::Send(line) => {
                    let result = self.craft.lock().command(&line, "test script");
                    let told = self.trial.as_mut().and_then(|trial| trial.was_sent(result));
                    told.iter().for_each(|line| self.log_test(line));
                }
                Wish::End => self.trial = None,
            }
        }
    }

    fn state(&self) -> State {
        let trouble = self.stage.trouble();
        let has_recorder = !matches!(trouble, Some(Trouble::NoRecorder { .. }));
        State {
            clock: (self.now * 1e9) as i64,
            has_recorder,
            is_recording: has_recorder && !self.is_stopped && !matches!(trouble, Some(Trouble::FullDisk { .. })),
            is_stopped: self.is_stopped,
            lost: 0,
            strangers: self.stage.strangers,
        }
    }

    fn interfaces(&self) -> Vec<Interface> {
        let craft = self.craft.lock();
        if craft.is_cut {
            return vec![];
        }
        let network = |name: &str, address: &str, leads_there| Network {
            name: name.into(),
            address: address.into(),
            leads_there,
        };
        vec![Interface {
            setup: Setup::Udp { spacecraft: "192.168.1.10".into(), tm_port: 1235, tc_port: 1234 },
            networks: vec![network("eth0", "192.168.1.2", true), network("wlan0", "10.0.0.7", false)],
            received: craft.last,
            lost: 0,
            strangers: self.stage.strangers,
            heard: (craft.simulator.clock() * 1e9) as i64,
            wanted: None,
        }]
    }
}
