use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};

use firstbeep_proto::packet::{is_late, next_count, skipped};
use firstbeep_proto::{Direction, Integrity, MessageKey, MessageKind, PrimaryHeader, Reading};

use super::{History, Ids};
use crate::bounded::Bounded;
use crate::limits::{GAPS, PACKETS, RECENT_PACKETS};
use crate::mission::messages::{foreign_name, is_foreign, report_of};
use crate::mission::{App, Report, Table};

#[derive(Clone, PartialEq, Debug)]
pub struct Packet {
    pub id: u32,
    pub t: f64,
    pub direction: Direction,
    /// None if the mission has no app for it.
    pub app: Option<App>,
    pub kind: MessageKind,
    /// None if the packet could not be read at all.
    pub key: Option<MessageKey>,
    /// What it is, for people.
    pub name: String,
    pub bytes: Vec<u8>,
    pub integrity: Integrity,
    /// Of an app that the mission file does not have.
    pub is_foreign: bool,
    /// Kept longer, because it is next to a damaged or missing packet.
    is_neighbour: bool,
}

impl Packet {
    pub fn is_command(&self) -> bool {
        self.direction == Direction::Command
    }

    pub fn is_damaged(&self) -> bool {
        self.integrity == Integrity::Wrong && !self.is_foreign
    }

    /// Damaged telemetry, which charts mark.
    fn is_flaw(&self) -> bool {
        self.is_damaged() && !self.is_command()
    }

    /// A good report with the values of its app, to compare others with.
    fn has_good_values(&self) -> bool {
        let report = self.key.as_ref().and_then(report_of);
        !self.is_damaged() && report.is_some_and(Report::has_values)
    }

    /// Makes room first when the log is full.
    fn is_routine(&self) -> bool {
        self.kind == MessageKind::Housekeeping && !self.is_damaged() && !self.is_neighbour
    }
}

/// Packets that should have come and did not.
#[derive(Clone, PartialEq, Debug)]
pub struct Gap {
    pub id: u32,
    pub app: App,
    pub t: f64,
    /// End of the gap, once telemetry is back.
    pub until: Option<f64>,
    /// First sequence count that was skipped. None while nothing arrives, and
    /// if nothing was skipped: then the app sent nothing.
    pub count: Option<u16>,
}

/// A damaged or missing packet.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Flaw {
    /// Number of the packet or the gap.
    pub id: u32,
    pub t: f64,
}

/// Whether a packet came in its turn.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Turn {
    Usual,
    /// Others overtook it, so its values are old.
    Late,
    /// It was here already. Networks sometimes deliver a datagram twice.
    Again,
}

#[derive(Clone, Copy)]
struct Last {
    /// The counts before, to recognise a packet that comes again, each with a
    /// fingerprint: some apps never count, and then only the contents differ.
    recent: [Option<(u16, u64)>; 4],
    count: u16,
    print: u64,
    t: f64,
    app: Option<App>,
}

fn fingerprint(bytes: &[u8]) -> u64 {
    let mut hasher = DefaultHasher::new();
    bytes.hash(&mut hasher);
    hasher.finish()
}

pub struct PacketLog {
    packets: Bounded<Packet>,
    gaps: Bounded<Gap>,
    /// Last packet per telemetry APID.
    last: HashMap<u16, Last>,
    /// Skipped counts that could not yet be put down to an app. In F´ all apps
    /// share the counter of one APID.
    unclaimed: Option<Missing>,
    /// The next good report of the app follows a flaw.
    follows_flaw: Table<App, bool>,
}

/// Sequence counts that were skipped: the first one, how many, and when the
/// packet before them arrived.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) struct Missing {
    first: u16,
    number: u16,
    since: f64,
}

impl PacketLog {
    pub(super) fn new() -> Self {
        PacketLog {
            packets: Bounded::new(PACKETS),
            gaps: Bounded::new(GAPS),
            last: HashMap::new(),
            unclaimed: None,
            follows_flaw: Table::filled(|| false),
        }
    }

    /// Oldest first.
    pub fn iter(&self) -> impl DoubleEndedIterator<Item = &Packet> {
        self.packets.iter()
    }

    pub fn len(&self) -> usize {
        self.packets.len()
    }

    pub fn is_empty(&self) -> bool {
        self.packets.is_empty()
    }

    pub fn get(&self, id: u32) -> Option<&Packet> {
        self.packets.iter().find(|p| p.id == id)
    }

    pub fn gap(&self, id: u32) -> Option<&Gap> {
        self.gaps.iter().find(|g| g.id == id)
    }

    pub fn gaps(&self) -> impl DoubleEndedIterator<Item = &Gap> {
        self.gaps.iter()
    }

    /// The first damaged packet of these apps in a time range.
    pub fn damaged_between(&self, apps: &[App], from: f64, to: f64) -> Option<Flaw> {
        let ours = |p: &&Packet| p.is_flaw() && p.app.is_some_and(|a| apps.contains(&a));
        let found = self.packets.iter().filter(ours).find(|p| p.t >= from && p.t < to)?;
        Some(Flaw { id: found.id, t: found.t })
    }

    /// The first gap of these apps that touches a time range.
    pub fn missing_between(&self, apps: &[App], from: f64, to: f64) -> Option<Flaw> {
        let touches = |g: &&Gap| g.t < to && g.until.is_none_or(|until| until > from);
        let found = self.gaps.iter().filter(touches).find(|g| apps.contains(&g.app))?;
        Some(Flaw { id: found.id, t: found.t.max(from) })
    }

    /// Whether a good packet comes in its turn.
    pub(super) fn turn(&self, reading: &Reading, bytes: &[u8]) -> Turn {
        let Some(last) = self.last.get(&reading.header.apid) else { return Turn::Usual };
        let count = reading.header.count;
        if reading.kind == MessageKind::Idle || !is_late(last.count, count) {
            return Turn::Usual;
        }
        let print = fingerprint(bytes);
        if (last.count, last.print) == (count, print) || last.recent.contains(&Some((count, print))) {
            Turn::Again
        } else if last.count == count {
            Turn::Usual
        } else {
            Turn::Late
        }
    }

    /// Compares the sequence count with the packet before.
    pub(super) fn missing_before(&mut self, reading: &Reading, app: Option<App>) -> Option<Missing> {
        let last = *self.last.get(&reading.header.apid)?;
        let number = skipped(last.count, reading.header.count)?;
        let missing = Missing { first: next_count(last.count), number, since: last.t };
        if last.app == app {
            return Some(missing);
        }
        if number > 0 {
            self.unclaimed = Some(missing);
        }
        None
    }

    /// Notes that an app is silent. True if that is new.
    pub(super) fn open_gap(&mut self, app: App, t: f64, ids: &mut Ids) -> bool {
        if self.gaps.iter().rev().any(|g| g.app == app && g.until.is_none()) {
            return false;
        }
        self.gaps.push(Gap { id: ids.next(), app, t, until: None, count: None });
        true
    }

    /// Ends the gap of an app that is heard again, and records one if sequence
    /// counts were skipped without a pause.
    pub(super) fn close_gap(
        &mut self,
        app: Option<App>,
        t: f64,
        missing: Option<Missing>,
        ids: &mut Ids,
        history: &mut History,
    ) {
        let Some(app) = app else { return };
        if let Some(gap) = self.gaps.iter_mut().rev().find(|g| g.app == app && g.until.is_none()) {
            let shared = self.unclaimed.take_if(|m| m.since >= gap.t - 1.0);
            (gap.until, gap.count) = (Some(t), missing.filter(|m| m.number > 0).or(shared).map(|m| m.first));
            if let Some(missing) = missing {
                history.correct_lost(app, gap.t, t, missing.number);
            }
        } else if let Some(Missing { first, number, since }) = missing.filter(|m| m.number > 0) {
            history.count_lost(app, since, number);
            let until = Some(t.max(since + 1.0));
            self.gaps.push(Gap { id: ids.next(), app, t: since, until, count: Some(first) });
            self.keep_neighbours(app);
        }
    }

    /// Keeps the packets on both sides of a flaw, to compare with.
    pub(super) fn keep_neighbours(&mut self, app: App) {
        self.follows_flaw[app] = true;
        let ours = |p: &&mut Packet| p.app == Some(app) && !p.is_command();
        if let Some(last) = self.packets.iter_mut().rev().find(ours) {
            last.is_neighbour = true;
        }
        let mut reports = self.packets.iter_mut().rev().filter(ours);
        if let Some(good) = reports.find(|p| p.has_good_values()) {
            good.is_neighbour = true;
        }
    }

    pub(super) fn log(
        &mut self,
        t: f64,
        app: Option<App>,
        name: String,
        bytes: Vec<u8>,
        reading: &Reading,
        ids: &mut Ids,
    ) {
        let direction = reading.header.direction;
        let is_wrong = reading.integrity == Integrity::Wrong;
        if direction == Direction::Telemetry {
            // The count of a damaged packet may itself be damaged. It is used
            // only if it is the expected one.
            let expected = self.last.get(&reading.header.apid).map(|last| next_count(last.count));
            if !is_wrong || expected == Some(reading.header.count) {
                let (count, print) = (reading.header.count, fingerprint(&bytes));
                let before = self.last.get(&reading.header.apid).copied();
                let mut recent = before.map_or([None; 4], |last| last.recent);
                recent.rotate_right(1);
                if let Some(newest) = recent.first_mut() {
                    *newest = before.map(|last| (last.count, last.print));
                }
                // One that was overtaken does not turn the count back.
                let next = match before.filter(|last| is_late(last.count, count)) {
                    Some(last) => {
                        if let Some(newest) = recent.first_mut() {
                            *newest = Some((count, print));
                        }
                        Last { recent, ..last }
                    }
                    None => Last { recent, count, print, t, app },
                };
                self.last.insert(reading.header.apid, next);
            }
        }
        let is_good_report = reading.kind == MessageKind::Housekeeping && !is_wrong;
        let is_neighbour = is_good_report && app.is_some_and(|a| std::mem::take(&mut self.follows_flaw[a]));
        let is_foreign = is_foreign(&bytes);
        // Read as something it is not.
        let is_misread = is_foreign && is_wrong;
        self.push(Packet {
            id: ids.next(),
            t,
            direction,
            app,
            kind: reading.kind,
            key: (!is_misread).then_some(reading.key),
            name: if is_misread { foreign_name(reading.header.apid) } else { name },
            bytes,
            integrity: reading.integrity,
            is_foreign,
            is_neighbour,
        });
    }

    /// Bytes that are not a packet in the standard in use.
    pub(super) fn log_unreadable(&mut self, t: f64, bytes: Vec<u8>, ids: &mut Ids) {
        let header = PrimaryHeader::read(&bytes).filter(|_| is_foreign(&bytes));
        self.push(Packet {
            id: ids.next(),
            t,
            direction: header.map_or(Direction::Telemetry, |header| header.direction),
            app: None,
            kind: MessageKind::Other,
            key: None,
            name: header.map_or("Not a packet of this standard".into(), |header| foreign_name(header.apid)),
            bytes,
            integrity: Integrity::Wrong,
            is_foreign: header.is_some(),
            is_neighbour: false,
        });
    }

    fn push(&mut self, packet: Packet) {
        if self.packets.len() >= PACKETS {
            // Commands, reports and events stay long enough to be looked up,
            // and damaged packets as long as their marks on the charts.
            let old = self.packets.len().saturating_sub(RECENT_PACKETS);
            let routine = self.packets.iter().take(old).position(Packet::is_routine);
            if let Some(at) = routine.or_else(|| self.packets.iter().position(|p| !p.is_damaged())) {
                self.packets.remove(at);
            }
        }
        self.packets.push(packet);
    }

    /// The good report before a packet, to compare its values with.
    pub fn good_report_before(&self, packet: &Packet) -> Option<&Packet> {
        let earlier = self.packets.iter().rev().filter(|p| p.id < packet.id && p.app == packet.app);
        earlier.into_iter().find(|p| p.has_good_values())
    }

    /// The telemetry just before and just after a gap.
    pub fn beside(&self, gap: &Gap) -> (Option<&Packet>, Option<&Packet>) {
        let ours = |p: &&Packet| p.app == Some(gap.app) && !p.is_command();
        let before = self.packets.iter().rev().filter(ours).find(|p| p.t <= gap.t && p.id < gap.id);
        let after = self.packets.iter().filter(ours).find(|p| p.id > gap.id && p.t > gap.t);
        (before, after)
    }

    /// Apps with other damaged telemetry within `seconds` of a packet.
    pub fn damaged_around(&self, packet: &Packet, seconds: f64) -> Vec<Option<App>> {
        let near = |p: &&Packet| p.is_flaw() && p.id != packet.id && (p.t - packet.t).abs() <= seconds;
        self.packets.iter().filter(near).map(|p| p.app).collect()
    }
}
