use firstbeep_proto::Request;

use super::{Outcome, request_id};
use crate::bounded::Bounded;
use crate::language::CommandRequest;
use crate::limits;
use crate::mission::App;

/// Seconds after the release time in which the first report should arrive.
const REPORT_WITHIN: f64 = 3.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Slot {
    /// On its way to the scheduler.
    Sending,
    Waiting,
    Released,
    Deleted,
    /// Will not run, and why.
    Lost(&'static str),
}

/// A time-tagged command in the on-board schedule.
#[derive(Clone, PartialEq, Debug)]
pub struct Activity {
    pub id: u32,
    pub request: CommandRequest,
    pub release: f64,
    pub slot: Slot,
    /// Sequence count of the command itself.
    pub count: u16,
    pub(super) packet: Vec<u8>,
}

impl Activity {
    pub fn app(&self) -> App {
        self.request.command.app
    }
}

/// What the ground expects to be on board, from the commands sent and the
/// reports received. Only the spacecraft knows for sure.
pub struct Schedule {
    activities: Bounded<Activity>,
    /// Commands are released when they are due.
    pub is_on: bool,
}

impl Schedule {
    pub(super) fn new() -> Self {
        Schedule { activities: Bounded::new(limits::SCHEDULED), is_on: true }
    }

    /// In the order they were sent.
    pub fn iter(&self) -> impl DoubleEndedIterator<Item = &Activity> {
        self.activities.iter()
    }

    pub fn waiting(&self) -> impl Iterator<Item = &Activity> {
        self.iter().filter(|a| a.slot == Slot::Waiting)
    }

    pub(super) fn add(&mut self, id: u32, mut request: CommandRequest, packet: Vec<u8>, release: f64) {
        request.at = None;
        let [_, _, high, low] = request_id(&packet);
        let count = u16::from_be_bytes([high, low]) & firstbeep_proto::packet::MAX_COUNT;
        self.activities.push(Activity { id, request, release, slot: Slot::Sending, count, packet });
    }

    fn set(&mut self, id: u32, slot: Slot) {
        if let Some(activity) = self.activities.iter_mut().find(|a| a.id == id) {
            activity.slot = slot;
        }
    }

    pub(super) fn lose(&mut self, id: u32, why: &'static str) {
        self.set(id, Slot::Lost(why));
    }

    /// The scheduler said whether it took the command.
    pub(super) fn insertion_reported(&mut self, id: u32, outcome: Outcome) {
        match outcome {
            Outcome::Done => self.set(id, Slot::Waiting),
            Outcome::Failed => self.lose(id, "Refused by the scheduler"),
            Outcome::Running | Outcome::TimedOut | Outcome::Unconfirmed => {}
        }
    }

    pub(super) fn delete_all(&mut self) {
        let waiting = self.activities.iter_mut().filter(|a| a.slot == Slot::Waiting);
        waiting.for_each(|a| a.slot = Slot::Deleted);
    }

    /// Deletes the command named by the arguments `apid` and `seq`.
    pub(super) fn delete_named(&mut self, args: &[String]) {
        let number = |i: usize| args.get(i).and_then(|a| a.parse::<u16>().ok());
        let (apid, count) = (number(0), number(1));
        let named = |a: &&mut Activity| Some(a.app().apid) == apid && Some(a.count) == count;
        let mut waiting = self.activities.iter_mut().filter(|a| a.slot == Slot::Waiting);
        if let Some(activity) = waiting.find(named) {
            activity.slot = Slot::Deleted;
        }
    }

    /// The first report about a waiting command shows that it was released.
    pub(super) fn released_by(&mut self, request: &Request) -> Option<Activity> {
        let Request::Packet(request) = request else { return None };
        let mut waiting = self.activities.iter_mut().filter(|a| a.slot == Slot::Waiting);
        let activity = waiting.find(|a| request_id(&a.packet) == *request)?;
        activity.slot = Slot::Released;
        Some(activity.clone())
    }

    /// Decides about commands that are overdue without a word. Returns those
    /// that were probably released.
    pub(super) fn decide_overdue(&mut self, now: f64, computer_is_silent: bool) -> Vec<Activity> {
        let is_on = self.is_on;
        let overdue = |a: &&mut Activity| a.slot == Slot::Waiting && now >= a.release + REPORT_WITHIN;
        let mut released = vec![];
        for activity in self.activities.iter_mut().filter(overdue) {
            activity.slot = if !is_on {
                Slot::Lost("The schedule was off when it was due")
            } else if computer_is_silent {
                Slot::Lost("The computer was off when it was due")
            } else {
                Slot::Released
            };
            if activity.slot == Slot::Released {
                released.push(activity.clone());
            }
        }
        released
    }
}
