//! Goes through the recording once more, around each run, to find out what was
//! sent during it, what came of that, and which packets are missing.
//!
//! The packets go through the same [`Ground`] as on the screens, so a report
//! says nothing about a command that the screens would not say.

use std::collections::{BTreeMap, HashMap, VecDeque};
use std::sync::{Arc, Mutex, PoisonError};

use firstbeep_core::ground::{Ground, Kind as CommandKind, Outcome, SentCommand};
use firstbeep_core::mission::messages::is_foreign;
use firstbeep_core::mission::packets;
use firstbeep_core::proto::packet::split;
use firstbeep_core::proto::{Integrity, PrimaryHeader, Stage};
use firstbeep_core::run::Raised;
use firstbeep_core::source::{Crossing, DataSource, Received};
use firstbeep_core::{format, wire};
use firstbeep_link::record::seconds;
use firstbeep_link::session::Result;
use firstbeep_link::{Reader, Record, RecordKind};

use super::PAGE;
use super::run::{Item, Sent, Window};
use crate::packet_counts::{PacketCounts, many};

const SECOND: i64 = 1_000_000_000;
/// What is read before a run. In cFS, the counters of an app have to be known
/// before its first command.
const BEFORE: i64 = 5 * 60 * SECOND;
/// What is read after it, for late answers to its last commands.
const AFTER: i64 = 60 * SECOND;
/// How long commands are looked for after the last sign of a run without an end.
const LOST: i64 = 120 * SECOND;
/// Records this close together are worked through in one go, in seconds.
const TOGETHER: f64 = 0.1;
/// Commands of the ground among which one that was just taken in is looked for.
/// Scheduled ones that came due at the same moment can be newer.
const NEWEST: usize = 100;

/// Says for each run which records have to be read. They are in the order of
/// their numbers.
pub fn plan(reader: &Reader, items: &mut [Item]) -> Result<()> {
    let mut later: Option<u64> = None;
    for item in items.iter_mut().rev() {
        if !item.has_ended {
            // Its last commands may have come after the last thing it said.
            let end = reader.id_before(item.until.saturating_add(LOST))?;
            item.last = item.last.max(later.map_or(end, |later| end.min(later.saturating_sub(1))));
        }
        item.window = Window {
            before: reader.id_before(item.from.saturating_sub(BEFORE))?,
            to: reader.id_before(item.until.saturating_add(AFTER))?.max(item.last),
        };
        later = Some(item.number);
    }
    Ok(())
}

/// Adds to each run what was sent during it, and what is missing.
pub fn replay(reader: &Reader, items: &mut [Item]) -> Result<()> {
    // Runs that follow each other closely share what is read around them.
    for group in items.chunk_by_mut(|a, b| b.window.before <= a.window.to) {
        let Some(mut after) = group.first().map(|first| first.window.before) else { continue };
        let to = group.iter().map(|item| item.window.to).max().unwrap_or_default();
        let mut pass = Pass::default();
        let mut coming = group.iter_mut();
        let mut present = coming.next();
        while after < to {
            let page = reader.records(after, PAGE)?;
            let Some(last) = page.last() else { break };
            after = last.id;
            for record in page.iter().filter(|record| record.id <= to) {
                if let Some(item) = present.take_if(|item| record.id > item.last) {
                    pass.leave(item);
                    present = coming.next();
                }
                pass.take(record, present.as_deref_mut().filter(|item| item.number <= record.id));
            }
            pass.look_again();
        }
        if let Some(item) = present {
            pass.leave(item);
        }
        pass.settle();
        for item in group {
            item.sent = pass.sent.remove(&item.number).unwrap_or_default();
        }
    }
    Ok(())
}

/// Records that the ground is about to work through.
#[derive(Clone, Default)]
struct Inbox(Arc<Mutex<VecDeque<Received>>>);

impl DataSource for Inbox {
    fn send(&mut self, _packet: &[u8], _now: f64) {
        // Never called: nobody commands here.
    }

    fn receive(&mut self, _now: f64) -> Vec<Received> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).drain(..).collect()
    }
}

/// One way through a part of the recording.
#[derive(Default)]
struct Pass {
    /// None before the first record.
    ground: Option<Ground>,
    inbox: Inbox,
    /// Time of the first record that waits in the inbox, and of the last one.
    waiting: Option<(f64, f64)>,
    packets: PacketCounts,
    damaged: u64,
    /// The counts when the present run began.
    begin: Option<(PacketCounts, u64)>,
    /// Who sends the next command.
    by: String,
    /// Commands by the number of the run that they were sent in.
    sent: BTreeMap<u64, Vec<Sent>>,
    /// Where a command of the ground is in `sent`.
    places: HashMap<u32, (u64, usize)>,
}

impl Pass {
    fn take(&mut self, record: &Record, item: Option<&mut Item>) {
        let t = seconds(record.t);
        if item.is_some() && self.begin.is_none() {
            self.begin = Some((self.packets.clone(), self.damaged));
        }
        match record.kind {
            RecordKind::Telemetry => split(&record.bytes).for_each(|packet| {
                self.packets.add(packet);
                self.damaged += u64::from(is_damaged(packet));
                self.give(t, Crossing::Telemetry, packet.to_vec());
            }),
            RecordKind::Command => {
                // Alone, so that it is known which of the ground's commands it is.
                self.work();
                self.give(t, Crossing::Command, record.bytes.clone());
                self.work();
                let by = std::mem::take(&mut self.by);
                if let Some(item) = item {
                    self.note_command(record, by, item.number);
                }
            }
            RecordKind::By => self.by = String::from_utf8_lossy(&record.bytes).into_owned(),
            RecordKind::Note => {
                let text = String::from_utf8_lossy(&record.bytes);
                let text = text.split_once('\n').map_or(text.as_ref(), |(_, text)| text);
                item.into_iter().for_each(|item| item.notes.push((t, text.into())));
            }
            RecordKind::Run => {
                let raised = Raised::read(&String::from_utf8_lossy(&record.bytes));
                if let Some((raised, item)) = raised.zip(item) {
                    item.remarks.push(format!("{} UTC: an alert was raised: {}", format::clock_ms(t), raised.text()));
                }
            }
            RecordKind::Test => {}
        }
    }

    fn give(&mut self, t: f64, what: Crossing, bytes: Vec<u8>) {
        let (first, _) = *self.waiting.get_or_insert((t, t));
        if t - first > TOGETHER {
            self.work();
        }
        self.waiting = Some((self.waiting.map_or(t, |(first, _)| first), t));
        self.inbox.0.lock().unwrap_or_else(PoisonError::into_inner).push_back(Received { t, what, bytes });
    }

    /// Lets the ground work through what waits.
    fn work(&mut self) {
        let Some((first, last)) = self.waiting.take() else { return };
        let inbox = &self.inbox;
        let ground = self.ground.get_or_insert_with(|| Ground::new(Box::new(inbox.clone()), first.floor() - 1.0));
        ground.poll(last);
    }

    fn note_command(&mut self, record: &Record, by: String, run: u64) {
        let t = seconds(record.t);
        // The ground keeps none that is not in the mission file.
        let newest = self.ground.iter().flat_map(|ground| ground.commands.iter().rev());
        let is_new = |c: &&SentCommand| c.t == t && !self.places.contains_key(&c.id);
        let own = newest.take(NEWEST).filter(is_new).find(|c| !matches!(c.kind, CommandKind::Released(_)));
        let request = wire::decode_command(&record.bytes).map(|request| request.text());
        let sent = Sent {
            t,
            record: record.id,
            count: PrimaryHeader::read(&record.bytes).map(|header| header.count),
            text: own.map(text_of).or(request).unwrap_or("Not in the mission file".into()),
            bytes: record.bytes.clone(),
            by,
            outcome: "Not known, because it is not in the mission file".into(),
            is_confirmed: false,
        };
        let id = own.map(|command| command.id);
        let list = self.sent.entry(run).or_default();
        if let Some(id) = id {
            self.places.insert(id, (run, list.len()));
        }
        list.push(sent);
    }

    /// Takes over what has become known about the commands. Often enough that
    /// the ground still has them all.
    fn look_again(&mut self) {
        for command in self.ground.iter().flat_map(|ground| ground.commands.iter()) {
            let place = self.places.get(&command.id);
            let sent = place.and_then(|(run, index)| self.sent.get_mut(run)?.get_mut(*index));
            if let Some(sent) = sent {
                (sent.outcome, sent.is_confirmed) = (outcome_of(command), command.outcome == Outcome::Done);
            }
        }
    }

    fn settle(&mut self) {
        self.work();
        self.look_again();
    }

    /// Notes what was missing while a run went on.
    fn leave(&mut self, item: &mut Item) {
        let Some((packets, damaged)) = self.begin.take() else { return };
        item.remarks.extend(self.packets.problems_since(&packets));
        let damaged = self.damaged.saturating_sub(damaged);
        if damaged > 0 {
            item.remarks
                .push(format!("{} arrived damaged. What was in there was not believed", many(damaged, "packet")));
        }
    }
}

/// Of a packet of another app, nobody knows whether it has a checksum.
fn is_damaged(packet: &[u8]) -> bool {
    packets().read(packet).is_ok_and(|reading| reading.integrity == Integrity::Wrong) && !is_foreign(packet)
}

fn text_of(command: &SentCommand) -> String {
    // The bytes stand beside it.
    if command.kind == CommandKind::Raw { command.path() } else { command.text.clone() }
}

/// The reason alone, such as "Out of range", could be read as a mere remark.
fn failure_of(command: &SentCommand) -> String {
    let reason = command.summary();
    let has_failed = |stage| command.stages.get(stage).is_some_and(|report| !report.ok);
    let what = if has_failed(Stage::Accepted) || has_failed(Stage::Started) { "Refused" } else { "Failed" };
    if reason.starts_with(what) { reason } else { format!("{what}: {reason}") }
}

fn outcome_of(command: &SentCommand) -> String {
    let outcome = match command.outcome {
        Outcome::Running => format!("Not known. {}, and nothing more was recorded about it", command.summary()),
        Outcome::Failed => failure_of(command),
        _ => command.summary(),
    };
    // Its own outcome comes later, when it is released.
    if matches!(command.kind, CommandKind::Schedule(_)) { format!("Scheduling: {outcome}") } else { outcome }
}
