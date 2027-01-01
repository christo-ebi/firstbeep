//! Carries out queues, runsheets and procedures, and watches the alerts. As on
//! the real server, it sees the spacecraft only through what was recorded.

use std::collections::VecDeque;
use std::mem::take;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use firstbeep_core::ground::Ground;
use firstbeep_core::proto::packet::split;
use firstbeep_core::run::{Action, Alert, News, Run, Runner};
use firstbeep_core::source::{Answer, Crossing, DataSource, Order, Received};
use firstbeep_link::record::seconds;
use firstbeep_link::{Record, RecordKind};

use crate::craft::Shared;

/// What it gets to see from before it began, in seconds.
pub const BEFORE: f64 = 300.0;

#[derive(Default)]
struct Mail {
    inbox: VecDeque<Received>,
    /// Signs the commands of the present run.
    by: String,
}

type SharedMail = Arc<Mutex<Mail>>;

fn lock(mail: &SharedMail) -> MutexGuard<'_, Mail> {
    mail.lock().unwrap_or_else(PoisonError::into_inner)
}

struct Link {
    craft: Shared,
    mail: SharedMail,
    answers: Vec<Answer>,
}

impl DataSource for Link {
    fn send(&mut self, _packet: &[u8], _now: f64) {
        // Never called: everything is ordered below.
    }

    fn receive(&mut self, now: f64) -> Vec<Received> {
        let inbox = &mut lock(&self.mail).inbox;
        let count = inbox.iter().take_while(|record| record.t <= now).count();
        inbox.drain(..count).collect()
    }

    fn order(&mut self, id: u32, order: Order) -> bool {
        let by = lock(&self.mail).by.clone();
        let result = match order {
            Order::Command(line) => self.craft.lock().command(&line, &by),
            Order::Raw(bytes) => self.craft.lock().raw(bytes, &by),
            Order::Note(bytes) => {
                self.craft.lock().write(RecordKind::Note, bytes);
                return true;
            }
        };
        self.answers.push(Answer { id, result });
        true
    }

    fn answers(&mut self) -> Vec<Answer> {
        take(&mut self.answers)
    }
}

pub struct Desk {
    craft: Shared,
    runner: Runner,
    pub ground: Ground,
    mail: SharedMail,
    /// Last record that it has seen.
    last: u64,
}

impl Desk {
    /// `alerts` are the saved ones, a line each.
    pub fn new(craft: Shared, alerts: &str) -> Desk {
        let mut runner = Runner::default();
        for line in alerts.lines() {
            // One that fits no more is left out.
            let _ = runner.act(Action::AddAlert(line.into()), "", 0.0);
        }
        let mail = SharedMail::default();
        let (begin, last) = {
            let craft = craft.lock();
            (craft.now - BEFORE, craft.before(craft.now - BEFORE))
        };
        let link = Link { craft: craft.clone(), mail: mail.clone(), answers: vec![] };
        Desk { craft, runner, ground: Ground::new(Box::new(link), begin.floor()), mail, last }
    }

    /// What is running, in words.
    pub fn running(&self) -> Option<String> {
        self.runner.active().map(Run::title)
    }

    /// As screens get them.
    pub fn alerts(&self) -> String {
        Alert::list_to_text(&self.runner.alerts)
    }

    /// As they are saved.
    pub fn saved_alerts(&self) -> String {
        self.runner.alerts.iter().map(|alert| alert.condition.source() + "\n").collect()
    }

    /// Returns whether the alerts have changed.
    pub fn act(&mut self, action: Action, by: &str, now: f64) -> Result<bool, String> {
        let result = self.runner.act(action, by, now);
        self.sign();
        Ok(self.tell(result?))
    }

    /// Goes on with what is running. Returns whether the alerts have changed.
    pub fn poll(&mut self, now: f64) -> bool {
        self.look();
        self.ground.poll(now);
        let news = self.runner.poll(&mut self.ground, now);
        // All of them, also after the first that says yes.
        news.into_iter().map(|news| self.tell(news)).fold(false, |any, changed| any | changed)
    }

    /// Takes in what was recorded since it last looked.
    fn look(&mut self) {
        let records = self.craft.lock().records(self.last, u64::MAX, usize::MAX);
        self.last = records.last().map_or(self.last, |record| record.id);
        let received = records.into_iter().flat_map(received);
        lock(&self.mail).inbox.extend(received);
    }

    fn sign(&self) {
        let sign = |run: &Run| if run.by.is_empty() { run.title() } else { format!("{}, {}", run.by, run.title()) };
        lock(&self.mail).by = self.runner.active().map(sign).unwrap_or_default();
    }

    fn tell(&self, news: News) -> bool {
        let text = match news {
            News::Run(run) => run.to_text(),
            News::Raised(raised) => raised.to_text(),
            News::Alerts => return true,
        };
        self.craft.lock().write(RecordKind::Run, text.into_bytes());
        self.sign();
        false
    }
}

/// What matters for running something.
fn received(record: Record) -> Vec<Received> {
    let t = seconds(record.t);
    match record.kind {
        RecordKind::Telemetry => split(&record.bytes)
            .map(|packet| Received { t, what: Crossing::Telemetry, bytes: packet.to_vec() })
            .collect(),
        RecordKind::Command => vec![Received { t, what: Crossing::Command, bytes: record.bytes }],
        _ => vec![],
    }
}
