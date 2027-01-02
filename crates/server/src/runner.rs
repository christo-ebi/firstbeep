//! Carries out queues, runsheets and procedures, and watches the alerts, whether
//! or not a screen is open.
//!
//! It sees the spacecraft like a screen: it takes a seat, and reads the same
//! records. What it does becomes records too, so all screens show the same, and
//! it stays with the recording.

use std::collections::VecDeque;
use std::path::Path;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::Duration;

use firstbeep_core::ground::Ground;
use firstbeep_core::mission::folder::{ALERTS, beside};
use firstbeep_core::mission::install;
use firstbeep_core::proto::packet::split;
use firstbeep_core::run::{Action, Alert, News, Run, Runner};
use firstbeep_core::source::{Answer, Crossing, DataSource, Order, Received};
use firstbeep_link::record::{now, seconds};
use firstbeep_link::web::ToScreen;
use firstbeep_link::{Reader, Record, RecordKind};
use tokio::sync::{mpsc::error::TryRecvError, oneshot};

use crate::hub::{Hub, Seat};
use crate::mission_folder::write;

const PAUSE: Duration = Duration::from_millis(50);
/// Records from before it began that it gets to see, in nanoseconds.
const BEFORE: i64 = 5 * 60 * 1_000_000_000;
/// Records are looked at a moment after they arrived, so that they are in order.
const BEHIND: f64 = 0.05;
/// Last records about runs in which one that never ended is looked for.
const LOOK_BACK: usize = 200;

/// Something to do, who wants it, and the way back.
pub struct Wish {
    action: Action,
    by: String,
    answer: oneshot::Sender<Result<(), String>>,
}

/// What others see of it.
#[derive(Default)]
pub struct Desk {
    wishes: Mutex<Option<Sender<Wish>>>,
    /// What is being carried out, in words.
    running: Mutex<Option<String>>,
    /// All alerts, as screens get them.
    alerts: Mutex<String>,
}

fn lock<T>(what: &Mutex<T>) -> MutexGuard<'_, T> {
    what.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Desk {
    pub fn running(&self) -> Option<String> {
        lock(&self.running).clone()
    }

    pub fn alerts(&self) -> String {
        lock(&self.alerts).clone()
    }

    pub async fn act(&self, action: Action, by: String) -> Result<(), String> {
        let gone = || "The runner has stopped. Restart the server".to_string();
        let (answer, answered) = oneshot::channel();
        let wish = Wish { action, by, answer };
        let was_told = lock(&self.wishes).as_ref().is_some_and(|way| way.send(wish).is_ok());
        if was_told { answered.await.map_err(|_| gone())? } else { Err(gone()) }
    }
}

pub fn start(hub: Arc<Hub>) -> Result<(), String> {
    let (way, wishes) = channel();
    *lock(&hub.desk.wishes) = Some(way);
    let run = move || {
        install(hub.mission);
        Loop::new(hub).run(&wishes);
    };
    thread::Builder::new().name("runner".into()).spawn(run).map(|_| ()).map_err(|e| e.to_string())
}

/// What has arrived, and the way out.
struct Link {
    hub: Arc<Hub>,
    inbox: Arc<Mutex<VecDeque<Received>>>,
    answers: Vec<Answer>,
    by: Arc<Mutex<String>>,
}

impl DataSource for Link {
    fn send(&mut self, _packet: &[u8], _now: f64) {
        // Never called: everything is ordered below.
    }

    fn receive(&mut self, now: f64) -> Vec<Received> {
        let mut inbox = lock(&self.inbox);
        let count = inbox.iter().take_while(|record| record.t <= now).count();
        inbox.drain(..count).collect()
    }

    fn order(&mut self, id: u32, order: Order) -> bool {
        let by = lock(&self.by).clone();
        let result = match order {
            Order::Command(line) => self.hub.command(&line, &by),
            Order::Raw(bytes) => self.hub.raw(bytes, &by),
            Order::Note(bytes) => {
                self.hub.write(RecordKind::Note, bytes);
                return true;
            }
        };
        self.answers.push(Answer { id, result });
        true
    }

    fn answers(&mut self) -> Vec<Answer> {
        std::mem::take(&mut self.answers)
    }
}

/// The session as this program sees it.
struct Session {
    name: std::path::PathBuf,
    ground: Ground,
    seat: Option<Seat>,
    /// Number of the last record that it has seen.
    last: u64,
}

struct Loop {
    hub: Arc<Hub>,
    runner: Runner,
    session: Option<Session>,
    inbox: Arc<Mutex<VecDeque<Received>>>,
    /// How a run stood last. Said again once the recorder is back, which may have missed it.
    told: Option<Box<Run>>,
    had_recorder: bool,
    /// Signs the commands of the present run.
    by: Arc<Mutex<String>>,
}

impl Loop {
    fn new(hub: Arc<Hub>) -> Loop {
        let mut runner = Runner::default();
        let saved = std::fs::read_to_string(beside(hub.tests.mission(), ALERTS)).unwrap_or_default();
        for line in saved.lines().filter(|line| !line.trim().is_empty() && !line.starts_with('#')) {
            if let Err(problem) = runner.act(Action::AddAlert(line.into()), "", 0.0) {
                eprintln!("{ALERTS}: {line}: {problem}");
            }
        }
        *lock(&hub.desk.alerts) = Alert::list_to_text(&runner.alerts);
        Loop { hub, runner, session: None, inbox: Arc::default(), told: None, had_recorder: false, by: Arc::default() }
    }

    fn run(mut self, wishes: &Receiver<Wish>) {
        loop {
            match wishes.recv_timeout(PAUSE) {
                Ok(wish) => {
                    let result = self.act(wish.action, &wish.by);
                    let _ = wish.answer.send(result);
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return,
            }
            self.keep_seat();
            self.say_again();
            self.listen();
            let t = seconds(now()) - BEHIND;
            let Some(session) = &mut self.session else { continue };
            session.ground.poll(t);
            let news = self.runner.poll(&mut session.ground, t);
            news.into_iter().for_each(|news| self.tell(news));
        }
    }

    fn act(&mut self, action: Action, by: &str) -> Result<(), String> {
        let is_start =
            matches!(action, Action::StartQueue { .. } | Action::StartProcedure(_) | Action::StartSheet { .. });
        let changes_alerts = matches!(action, Action::AddAlert(_) | Action::RemoveAlert(_));
        if is_start {
            // It belongs into a recording, and needs to see the spacecraft.
            self.keep_seat();
            if self.session.is_none() {
                return Err("The recorder is not running yet".into());
            }
        }
        if is_start && self.runner.active().is_none() {
            // Said before looking, and a test looks after saying it. So never both.
            *lock(&self.hub.desk.running) = Some("queue or runsheet".into());
            if self.hub.tests.is_running() {
                *lock(&self.hub.desk.running) = None;
                return Err("A test is running. Stop it first, or wait".into());
            }
        }
        let result = self.runner.act(action, by, seconds(now()) - BEHIND);
        self.say_what_runs();
        let news = result?;
        if changes_alerts {
            // Before anyone is told, so that what they see is also kept.
            self.save_alerts();
        }
        self.tell(news);
        Ok(())
    }

    fn say_what_runs(&self) {
        let running = self.runner.active();
        *lock(&self.hub.desk.running) = running.map(Run::title);
        let by =
            running.map(|run| if run.by.is_empty() { run.title() } else { format!("{}, {}", run.by, run.title()) });
        *lock(&self.by) = by.unwrap_or_default();
    }

    fn tell(&mut self, news: News) {
        match news {
            News::Run(run) => {
                self.told = Some(run.clone());
                self.hub.write(RecordKind::Run, run.to_text().into_bytes());
                self.say_what_runs();
            }
            News::Raised(raised) => self.hub.write(RecordKind::Run, raised.to_text().into_bytes()),
            News::Alerts => {
                let text = Alert::list_to_text(&self.runner.alerts);
                lock(&self.hub.desk.alerts).clone_from(&text);
                self.hub.tell_screens(&ToScreen::Alerts(text));
            }
        }
    }

    fn save_alerts(&self) {
        let _one_at_a_time = self.hub.bench();
        let lines: String = self.runner.alerts.iter().map(|alert| alert.condition.source() + "\n").collect();
        if let Err(problem) = write(&beside(self.hub.tests.mission(), ALERTS), &lines) {
            eprintln!("The alerts were not saved: {}", problem.1);
        }
    }

    /// While the recorder was away, nobody could write down how a run went on, and every
    /// screen would show it as it stood before.
    fn say_again(&mut self) {
        let has_recorder = self.hub.state().has_recorder;
        if !std::mem::replace(&mut self.had_recorder, has_recorder)
            && has_recorder
            && let Some(run) = &self.told
        {
            self.hub.write(RecordKind::Run, run.to_text().into_bytes());
        }
    }

    /// Takes a seat, or another one if it was taken away.
    fn keep_seat(&mut self) {
        if self.session.as_ref().is_some_and(|session| session.seat.is_some()) {
            return;
        }
        let Some(seat) = self.hub.join() else { return };
        let Ok(reader) = Reader::open(&seat.session) else { return };
        let is_same = self.session.as_ref().is_some_and(|session| session.name == seat.session);
        if !is_same {
            self.enter(&seat.session, &reader);
        }
        let Some(session) = &mut self.session else { return };
        // What was missed, up to where the seat goes on.
        while session.last < seat.last {
            let records = reader.records(session.last, 2_000).unwrap_or_default();
            let Some(last) = records.last() else { break };
            session.last = last.id;
            records.into_iter().for_each(|record| receive(&self.inbox, record));
        }
        session.seat = Some(seat);
    }

    /// Goes over to another session. Whatever was running belongs to the old one.
    fn enter(&mut self, name: &Path, reader: &Reader) {
        lock(&self.inbox).clear();
        let from = reader.id_before(now() - BEFORE).unwrap_or_default();
        let start = reader.records(from, 1).ok().and_then(|records| Some(seconds(records.first()?.t)));
        let link = Link { hub: self.hub.clone(), inbox: self.inbox.clone(), answers: vec![], by: self.by.clone() };
        let ground = Ground::new(Box::new(link), start.unwrap_or_else(|| seconds(now())).floor() - 1.0);
        self.session = Some(Session { name: name.into(), ground, seat: None, last: from });
        self.told = None;
        if self.runner.active().is_some() {
            if let Ok(News::Run(mut run)) = self.runner.act(Action::Stop, "", seconds(now())) {
                run.note = "Another recording began".into();
                self.tell(News::Run(run));
            }
            return;
        }
        // One that never ended would look as if it were still running.
        let before = reader.last_ones_of(RecordKind::Run, LOOK_BACK).unwrap_or_default();
        let last = before.iter().rev().find_map(|record| Run::read(&String::from_utf8_lossy(&record.bytes)));
        if let Some(mut run) = last.filter(|run| !run.is_over()) {
            run.stop(seconds(now()));
            run.note = "The server ended before it did".into();
            self.tell(News::Run(run.into()));
        }
    }

    fn listen(&mut self) {
        let Some(session) = &mut self.session else { return };
        while let Some(seat) = &mut session.seat {
            match seat.messages.try_recv() {
                Ok(message) => {
                    if let Ok(ToScreen::Records(records)) = ToScreen::read(&message) {
                        for record in records {
                            if record.id <= session.last {
                                continue;
                            }
                            session.last = record.id;
                            receive(&self.inbox, record);
                        }
                    }
                }
                Err(TryRecvError::Empty) => return,
                Err(TryRecvError::Disconnected) => session.seat = None,
            }
        }
    }
}

fn receive(inbox: &Mutex<VecDeque<Received>>, record: Record) {
    let t = seconds(record.t);
    let what = match record.kind {
        RecordKind::Telemetry => {
            let packets = split(&record.bytes);
            let packets = packets.map(|packet| Received { t, what: Crossing::Telemetry, bytes: packet.to_vec() });
            return lock(inbox).extend(packets);
        }
        RecordKind::Command => Crossing::Command,
        // Only what matters for running something.
        RecordKind::Note | RecordKind::Test | RecordKind::Run | RecordKind::By => return,
    };
    lock(inbox).push_back(Received { t, what, bytes: record.bytes });
}
