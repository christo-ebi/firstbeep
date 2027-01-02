//! The ground side of the link: everything that is worked out from the packets
//! that were sent and received.
//!
//! [`Ground::poll`] takes what has arrived from the [`DataSource`] and passes
//! each packet to the parts below. A real link and the simulator go through
//! exactly the same code.
//!
//! - [`History`]: values and packet counts for every second.
//! - [`PacketLog`]: the packets themselves, and which ones are missing.
//! - [`CommandLog`]: commands sent, and what was reported about them.
//! - [`Schedule`]: time-tagged commands that wait on board.
//! - [`HealthMonitor`]: limits, and whether data is still coming.

mod commands;
mod effect;
mod event_kind;
mod health;
mod history;
mod links;
mod packets;
mod schedule;

use firstbeep_proto::packet::PRIMARY_LEN;
use firstbeep_proto::{Direction, Failure, Integrity, MessageKind, Reading, Severity, Stage};

use crate::bounded::Bounded;
use crate::language::CommandRequest;
use crate::limits;
use crate::mission::messages::{self, app_of, failure_text, stage_label};
use crate::mission::{App, Health, Operation, Param, Report, ScheduleOperation, Subsystem, Table, mission, packets};
use crate::run::{Raised, Run, RunLog, TestLine, TestLog};
use crate::source::{Answer, Crossing, DataSource, Order, Received, note_bytes};
use crate::traffic::TrafficMeter;
use crate::wire::{self, RawPacket};

pub use commands::{CommandLog, Kind, Outcome, SentCommand, StageReport, TIMEOUT};
pub use effect::Effect;
pub use event_kind::EventKind;
use firstbeep_proto::packet::Turn;
pub use health::{HealthMonitor, check_name};
pub use history::{History, PacketTotals};
use links::Links;
pub use packets::{Flaw, Gap, Packet, PacketLog};
pub use schedule::{Activity, Schedule, Slot};

/// After a longer pause, such as a laptop that slept, the time in between is
/// left empty instead of being worked through second by second.
const LONGEST_CATCH_UP: f64 = 120.0;

#[derive(Clone, PartialEq, Debug)]
pub struct Event {
    pub id: u32,
    pub t: f64,
    /// None where nothing tells which app sent it.
    pub app: Option<App>,
    pub severity: Severity,
    /// The severity as whoever raised the event calls it.
    pub label: &'static str,
    pub text: String,
    /// Raised on the ground, for example by a limit, and not sent by the subsystem.
    pub from_ground: bool,
    /// Parameter that shows best what happened.
    pub param: Option<Param>,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Note {
    pub id: u32,
    pub t: f64,
    pub text: String,
    /// Subsystem page it was written on, or none for the whole bench.
    pub subsystem: Option<Subsystem>,
    /// Who wrote it, if that is known.
    pub by: Option<String>,
}

/// Counts changes by subject, so that a screen redraws only what it must.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct Revisions {
    /// Values, health and packet counts.
    pub values: u64,
    /// Commands, the schedule, events and notes.
    pub activity: u64,
    pub packets: u64,
}

pub struct Ground {
    source: Box<dyn DataSource>,
    pub history: History,
    pub packets: PacketLog,
    pub commands: CommandLog,
    pub schedule: Schedule,
    pub health: HealthMonitor,
    pub events: Bounded<Event>,
    pub notes: Bounded<Note>,
    pub tests: TestLog,
    pub runs: RunLog,
    /// How many alerts were raised, and the last one.
    pub raised: (u64, Option<(f64, Raised)>),
    /// Seconds between two reports, as far as the ground knows.
    pub report_periods: Table<Report, u32>,
    /// From which report, and in which second, the limits of a value were checked last.
    checked: Table<Param, Option<(f64, Option<Report>)>>,
    /// See [`DataSource::connections`].
    connections: u32,
    /// Bytes on the link, by message.
    pub traffic: TrafficMeter,
    pub revisions: Revisions,
    links: Links,
    /// Numbers for packets, gaps, commands, events and notes. They only grow,
    /// so they also tell the order.
    ids: Ids,
    /// Packets that a server is sending for us, with the number of the order.
    expected: Vec<(u32, Vec<u8>)>,
    /// Who sends the next command, or writes the next note.
    next_by: Option<String>,
}

/// Hands out a new number each time.
#[derive(Default)]
struct Ids(u32);

impl Ids {
    /// The number that comes next.
    fn peek(&self) -> u32 {
        self.0.wrapping_add(1)
    }

    fn next(&mut self) -> u32 {
        self.0 = self.0.wrapping_add(1);
        self.0
    }
}

impl Ground {
    /// Listens to `source` from `start` on.
    pub fn new(source: Box<dyn DataSource>, start: f64) -> Self {
        let report_periods = usual_periods();
        let mut history = History::new(start.floor());
        history.expect_reports(&report_periods);
        Ground {
            source,
            history,
            packets: PacketLog::new(),
            commands: CommandLog::new(),
            schedule: Schedule::new(),
            health: HealthMonitor::new(),
            events: Bounded::new(limits::EVENTS),
            notes: Bounded::new(limits::NOTES),
            tests: TestLog::new(),
            runs: RunLog::new(),
            raised: (0, None),
            next_by: None,
            report_periods,
            checked: Table::filled(|| None),
            connections: 0,
            traffic: TrafficMeter::new(start.floor()),
            revisions: Revisions::default(),
            links: Links::new(),
            ids: Ids::default(),
            expected: vec![],
        }
    }

    /// Lets the numbers of packets, commands and events begin after this one, so
    /// that those of two sessions are never the same.
    pub fn number_from(mut self, number: u32) -> Self {
        self.ids = Ids(number);
        self
    }

    /// Takes in everything that happened up to `now`. What changed can be seen
    /// from [`Ground::revisions`].
    pub fn poll(&mut self, now: f64) {
        let connections = self.source.connections();
        if std::mem::replace(&mut self.connections, connections) != connections {
            self.commands.lose_answers();
        }
        let answers = self.source.answers();
        answers.into_iter().for_each(|answer| self.take_answer(answer));
        let received = self.source.receive(now);
        if now - self.history.last_t() > LONGEST_CATCH_UP {
            self.history.skip_to(now - 1.0);
            self.links.forget_times(now);
        }
        for packet in received {
            self.open_seconds(packet.t);
            match packet.what {
                Crossing::Telemetry => self.receive(packet),
                Crossing::Command => self.observe_command(packet),
                Crossing::Note => self.observe_note(&packet),
                Crossing::Run => self.observe_run(&packet),
                Crossing::By => self.next_by = Some(String::from_utf8_lossy(&packet.bytes).into_owned()),
                Crossing::Test => {
                    self.revisions.activity += 1;
                    let line = TestLine::read(&packet.bytes);
                    line.into_iter().for_each(|line| self.tests.take(line, packet.t));
                }
            }
        }
        self.open_seconds(now);
        self.expire_commands(now);
        self.release_scheduled(now);
    }

    /// Starts every second up to `t`, and closes the ones before it.
    fn open_seconds(&mut self, t: f64) {
        /// After so much silence everything is stale and every stop is reported. Going on
        /// second by second would only take time, for years if a clock has jumped.
        const SILENCE: f64 = 2.0 * crate::limits::HISTORY_SECONDS as f64;
        let begin = self.history.last_t();
        while self.history.last_t() + 1.0 <= t {
            if self.history.last_t() - begin > SILENCE && t - self.history.last_t() > SILENCE {
                self.history.skip_to(t);
                return;
            }
            self.close_second(self.history.last_t());
            self.history.open_second();
            self.lose_old();
            self.revisions.values += 1;
        }
    }

    /// Looks for what should have arrived in a second and did not.
    fn close_second(&mut self, second: f64) {
        for app in self.links.silent_apps(second, &self.report_periods) {
            self.history.count_lost(app, second, 1);
            if self.packets.open_gap(app, second, &mut self.ids) {
                self.packets.keep_neighbours(app);
            }
        }
        for subsystem in self.links.newly_stopped(second, &self.report_periods) {
            let text = format!("{} telemetry stopped", subsystem.name);
            self.raise(second, subsystem.hero, Severity::High, text);
        }
        self.work_out(second);
    }

    /// Forgets the state of what is too old.
    fn lose_old(&mut self) {
        for param in Param::all() {
            if self.history.latest(param).is_nan() {
                self.health.lose(param);
            }
        }
    }

    fn receive(&mut self, received: Received) {
        let Received { t, bytes, .. } = received;
        self.revisions.packets += 1;
        let Ok(reading) = packets().read(&bytes) else {
            self.traffic.count_unreadable(t, &bytes);
            self.packets.log_unreadable(t, bytes, &mut self.ids);
            return;
        };
        if reading.kind == MessageKind::Idle {
            // Fills up the link, which it is counted for. There is nothing in it.
            return self.traffic.count(t, None, &bytes, &reading);
        }
        let is_damaged = reading.integrity == Integrity::Wrong;
        let turn = if is_damaged { Turn::Usual { missing: None } } else { self.packets.turn(&reading, &bytes, t) };
        if turn == Turn::Again {
            // Shown, but not believed twice: a second report could be taken for
            // the answer to another command.
            self.traffic.count(t, app_of(&reading.key), &bytes, &reading);
            let name = format!("{}, received again", messages::describe(&bytes, &reading));
            return self.packets.log(t, app_of(&reading.key), name, bytes, &reading, &mut self.ids);
        }
        let event = if is_damaged { None } else { wire::read_event(&bytes, &reading) };
        let key_app = app_of(&reading.key);
        let source = event.as_ref().map(|event| messages::profile().event_source(event, key_app));
        let app = key_app.or(source.and_then(|s| s.app));

        // An F´ packet can carry reports of many apps.
        let reports = if is_damaged { vec![] } else { wire::reports_in(&bytes, &reading) };
        let mut heard: Vec<App> = app.into_iter().chain(reports.iter().map(|(report, _)| report.app)).collect();
        heard.sort_unstable();
        heard.dedup();
        for subsystem in heard.iter().filter_map(|app| self.links.hear(*app, t)).collect::<Vec<_>>() {
            self.raise(t, subsystem.hero, Severity::Info, format!("{} telemetry is back", subsystem.name));
        }
        self.traffic.count(t, app, &bytes, &reading);
        if let (Turn::Late, Some(app)) = (turn, app) {
            // It was counted as missing.
            self.history.find_late(app, t);
        }
        let missing =
            if is_damaged || turn == Turn::Late { None } else { self.packets.missing_before(&reading, app, t) };
        self.packets.close_gap(app, t, missing, &mut self.ids, &mut self.history);
        self.history.count_received(app, t, is_damaged);
        for other in heard.into_iter().filter(|other| Some(*other) != app) {
            self.history.count_received(Some(other), t, false);
        }
        // A damaged packet is kept to look at, but nothing in it is believed.
        if is_damaged {
            if let Some(app) = app {
                self.packets.keep_neighbours(app);
            }
            let name = messages::describe(&bytes, &reading);
            self.packets.log(t, app, name, bytes, &reading, &mut self.ids);
            return;
        }
        let (name, app) = match reading.kind {
            MessageKind::CommandReport => self.take_report(t, &bytes, &reading, app),
            MessageKind::Housekeeping => {
                // An old value must not replace a newer one.
                if turn != Turn::Late {
                    self.take_values(t, &bytes, &reading, app);
                }
                (messages::describe(&bytes, &reading), app)
            }
            _ => (messages::describe(&bytes, &reading), app),
        };
        let Some((event, source)) = event.zip(source) else {
            self.packets.log(t, app, name, bytes, &reading, &mut self.ids);
            return;
        };
        let name = format!("Event, {}", source.label.to_lowercase());
        self.packets.log(t, app, name, bytes, &reading, &mut self.ids);
        self.add_event(Event {
            id: 0,
            t,
            app: source.app,
            severity: source.severity,
            label: source.label,
            text: event.text,
            from_ground: false,
            param: source.param,
        });
    }

    /// Stores the values of a housekeeping report and checks their limits.
    fn take_values(&mut self, t: f64, bytes: &[u8], reading: &Reading, app: Option<App>) {
        self.revisions.values += 1;
        for value in wire::report_values(bytes, reading) {
            self.take_value(t, value.param, value.value, Some(value.report));
        }
        if let (Some(app), Some(counters)) = (app, messages::command_counters(bytes, reading)) {
            let decided = self.commands.count_changed(app, counters, t);
            decided.into_iter().for_each(|id| self.after_report(id));
        }
    }

    /// Stores a value and checks its limits. Every one of them, however quickly they come.
    /// Only if several reports carry it in the same second, those after the first are not
    /// counted again.
    fn take_value(&mut self, t: f64, param: Param, value: f64, report: Option<Report>) {
        self.history.store(param, t, value);
        let source = (t.floor(), report);
        let before = self.checked[param].filter(|(second, _)| *second == source.0);
        if value.is_nan() || before.is_some_and(|before| before != source) {
            return;
        }
        self.checked[param] = Some(source);
        // What is only sent when it changes does not come three times.
        let comes_again = self.history.usual_step(param).is_some();
        if let Some(change) = self.health.check(param, value, comes_again) {
            self.raise(t, param, change.severity(), change.text(param, value));
        }
    }

    /// Works out the values that depend on others. Without a present value for each
    /// of them there is none, rather than a wrong one.
    fn work_out(&mut self, second: f64) {
        for param in Param::all() {
            if let Some(formula) = &param.formula {
                let value = formula.result(|other| self.history.latest(other));
                if !value.is_nan() {
                    self.take_value(second, param, value, None);
                }
            }
        }
    }

    /// Updates the command a report is about. Returns a name for the packet, and
    /// its app: in F´ only the command tells it.
    fn take_report(&mut self, t: f64, bytes: &[u8], reading: &Reading, app: Option<App>) -> (String, Option<App>) {
        let Some(report) = packets().read_report(bytes, reading) else { return ("Unknown report".into(), app) };
        if let Some(activity) = self.schedule.released_by(&report.request) {
            self.log_release(activity);
        }
        let failure = packets().failure(&report).unwrap_or_else(|| Failure::Refused(failure_text(report.failure)));
        let what = match &failure {
            _ if report.ok => stage_label(report.stage),
            Failure::Refused(_) => failed_label(report.stage),
            Failure::Unknown(_) => "Outcome unknown",
        }
        .to_lowercase();
        let Some(id) = self.commands.take_report(&report, failure, t) else {
            return (format!("Unknown command {what}"), app);
        };
        self.after_report(id);
        let sent = self.commands.get(id);
        let count = sent.map_or(0, |c| c.count);
        (format!("TC {count} {what}"), app.or(sent.map(|c| c.app)))
    }

    /// Follows up on a command whose outcome may have become known.
    fn after_report(&mut self, id: u32) {
        self.revisions.activity += 1;
        let Some(sent) = self.commands.get(id).cloned() else { return };
        if let Kind::Schedule(activity) = sent.kind {
            self.schedule.insertion_reported(activity, sent.outcome);
        }
        if sent.outcome != Outcome::Done {
            return;
        }
        let operation = match sent.command.map(|c| c.operation) {
            Some(Operation::Schedule(operation)) => operation,
            Some(Operation::ReportPeriod) => return self.change_period(sent.app, &sent.args),
            _ => return,
        };
        match operation {
            ScheduleOperation::Enable => self.schedule.is_on = true,
            ScheduleOperation::Disable => self.schedule.is_on = false,
            ScheduleOperation::Reset => self.schedule.delete_all(),
            ScheduleOperation::Delete => self.schedule.delete_named(&sent.args),
            ScheduleOperation::Report => {}
        }
    }

    /// The arguments are the number of a report and its new period.
    fn change_period(&mut self, app: App, args: &[String]) {
        if let Some((report, period)) = period_change(app, args) {
            self.report_periods[report] = period;
            self.history.expect_reports(&self.report_periods);
        }
    }

    fn expire_commands(&mut self, now: f64) {
        for id in self.commands.expire(now) {
            let Some(sent) = self.commands.get(id).cloned() else { continue };
            // The connection broke before the server could say anything. The command may have
            // been sent and done, so nothing has timed out.
            if sent.is_ordered {
                self.revisions.activity += 1;
                continue;
            }
            let text = format!("TC {} {} timed out", sent.count, sent.path());
            self.raise_about(now, sent.app, sent.shows(), Severity::Medium, text);
            if let Kind::Schedule(activity) = sent.kind {
                self.schedule.lose(activity, "The scheduler did not answer");
            }
        }
    }

    /// Decides about scheduled commands that came due without any report.
    fn release_scheduled(&mut self, now: f64) {
        let is_silent = mission().scheduler.is_some_and(|app| self.links.is_silent(app.subsystem));
        let before = self.schedule.waiting().count();
        let released = self.schedule.decide_overdue(now, is_silent);
        released.into_iter().for_each(|activity| self.log_release(activity));
        if self.schedule.waiting().count() != before {
            self.revisions.activity += 1;
        }
    }

    /// Records a command that the spacecraft released from its schedule.
    fn log_release(&mut self, activity: Activity) {
        self.revisions.activity += 1;
        let id = self.ids.next();
        let kind = Kind::Released(activity.id);
        self.commands.log(id, kind, activity.app(), Some(activity.request), &activity.packet, activity.release);
    }

    /// An event that this ground system raises itself.
    fn raise(&mut self, t: f64, param: Param, severity: Severity, text: String) {
        self.raise_about(t, param.app, param, severity, text);
    }

    /// The same for another app than the parameter's.
    fn raise_about(&mut self, t: f64, app: App, param: Param, severity: Severity, text: String) {
        let label = check_name(severity).unwrap_or(severity.label());
        let (app, param) = (Some(app), Some(param));
        self.add_event(Event { id: 0, t, app, severity, label, text, from_ground: true, param });
    }

    fn add_event(&mut self, event: Event) {
        let id = self.ids.next();
        self.revisions.activity += 1;
        self.events.push(Event { id, ..event });
    }

    // ---- what the user does

    /// Sends a command and returns its number for [`CommandLog::get`]. If it
    /// cannot be sent, it is recorded as failed, with the reason.
    pub fn send(&mut self, request: CommandRequest, now: f64) -> u32 {
        self.revisions.activity += 1;
        let id = self.ids.peek();
        if self.source.order(id, Order::Command(request.text())) {
            self.commands.log_ordered(self.ids.next(), Kind::Command, request.command.app, Some(request), now);
            return id;
        }
        match self.prepare(&request, now) {
            Ok((command, None)) => {
                self.transmit(&command, now, Kind::Command, request.command.app, Some(request.clone()))
            }
            Ok((command, Some(release))) => self.send_scheduled(request, command, release, now),
            Err(reason) => {
                let id = self.ids.next();
                self.commands.log_not_sent(id, request, format!("Not sent. {reason}"), now);
                id
            }
        }
    }

    /// The packet, and the release time of a time-tagged command.
    fn prepare(&mut self, request: &CommandRequest, now: f64) -> Result<(Vec<u8>, Option<f64>), String> {
        let release = request.at.map(|when| when.resolve(now)).transpose()?;
        let packet = wire::encode_command(request, self.commands.next_count())?;
        self.commands.use_count();
        Ok((packet, release))
    }

    fn send_scheduled(&mut self, request: CommandRequest, command: Vec<u8>, release: f64, now: f64) -> u32 {
        match wire::encode_schedule(release, &command, self.commands.next_count()) {
            Ok(packet) => {
                self.commands.use_count();
                self.insert(request, command, release, &packet, now)
            }
            Err(reason) => {
                let id = self.ids.next();
                self.commands.log_not_sent(id, request, format!("Not sent. {reason}"), now);
                id
            }
        }
    }

    /// Sends a packet that puts a command into the schedule.
    fn insert(&mut self, request: CommandRequest, command: Vec<u8>, release: f64, packet: &[u8], now: f64) -> u32 {
        self.source.send(packet, now);
        self.record_insert(None, request, command, release, packet, now)
    }

    fn record_insert(
        &mut self,
        id: Option<u32>,
        request: CommandRequest,
        command: Vec<u8>,
        release: f64,
        packet: &[u8],
        t: f64,
    ) -> u32 {
        let activity = self.ids.next();
        self.schedule.add(activity, request.clone(), command, release);
        // Without a scheduler there is no such packet.
        let scheduler = mission().scheduler.unwrap_or(request.command.app);
        let id = self.record_sent(id, packet, t, Kind::Schedule(activity), scheduler, None);
        self.commands.name_schedule(id, request, release);
        id
    }

    /// Sends bytes exactly as given. None if they are not a command.
    pub fn send_raw(&mut self, raw: RawPacket, now: f64) -> Option<u32> {
        let app = raw.app.filter(|_| raw.sendable())?;
        let id = self.ids.peek();
        if self.source.order(id, Order::Raw(raw.bytes.clone())) {
            self.revisions.activity += 1;
            self.commands.log_ordered(self.ids.next(), Kind::Raw, app, raw.request, now);
            return Some(id);
        }
        self.source.send(&raw.bytes, now);
        self.record_raw(None, raw, app, now)
    }

    /// Records a command packet that has been sent, by whatever it contains.
    fn record_raw(&mut self, id: Option<u32>, raw: RawPacket, app: App, t: f64) -> Option<u32> {
        let intact = raw.integrity != Integrity::Wrong;
        if let Some((release, request)) = raw.scheduled.filter(|_| intact) {
            let command = packets().read_schedule(&raw.bytes)?.1.to_vec();
            return Some(self.record_insert(id, request, command, release, &raw.bytes, t));
        }
        let kind = if raw.request.is_some() { Kind::Command } else { Kind::Raw };
        Some(self.record_sent(id, &raw.bytes, t, kind, app, raw.request))
    }

    /// Hands a packet to the link first, then records it.
    fn transmit(&mut self, packet: &[u8], now: f64, kind: Kind, app: App, request: Option<CommandRequest>) -> u32 {
        self.source.send(packet, now);
        self.record_sent(None, packet, now, kind, app, request)
    }

    /// Records a packet that has been sent. An order that led to it keeps its `id`.
    fn record_sent(
        &mut self,
        id: Option<u32>,
        packet: &[u8],
        t: f64,
        kind: Kind,
        app: App,
        request: Option<CommandRequest>,
    ) -> u32 {
        self.revisions.activity += 1;
        self.revisions.packets += 1;
        let id = id.unwrap_or_else(|| self.ids.next());
        self.commands.replace_order(id);
        self.commands.log(id, kind, app, request, packet, t);
        let name = self.commands.get(id).map(SentCommand::path).unwrap_or_default();
        if let Ok(reading) = packets().read(packet) {
            self.traffic.count(t, Some(app), packet, &reading);
            self.packets.log(t, Some(app), name, packet.to_vec(), &reading, &mut self.ids);
        }
        id
    }

    // ---- what a server does for everyone

    fn take_answer(&mut self, answer: Answer) {
        self.revisions.activity += 1;
        match answer.result {
            // The packet itself may have been quicker than the answer.
            Ok(packet) if self.commands.adopt(answer.id, &packet) => {}
            Ok(packet) => {
                // One that never came back is not worth waiting for any more.
                self.expected.truncate(limits::COMMANDS);
                self.expected.push((answer.id, packet));
            }
            Err(reason) => self.commands.refuse(answer.id, reason),
        }
    }

    /// A command that the server sent, for us or for somebody else.
    fn observe_command(&mut self, received: Received) {
        let Received { t, bytes, .. } = received;
        let by = self.next_by.take();
        self.commands.follow(&bytes);
        // Sequence counts differ, so equal bytes mean the same command.
        let position = self.expected.iter().position(|(_, packet)| *packet == bytes);
        // If the connection broke before the answer came, the order is still open. It is this
        // command, and not a second one.
        let same = |raw: &RawPacket| self.commands.unanswered_like(raw.request.as_ref()?, t);
        let id = position.map(|i| self.expected.remove(i).0);
        let id = id.or_else(|| RawPacket::from_bytes(bytes.clone()).ok().as_ref().and_then(same));
        let raw = RawPacket::from_bytes(bytes.clone()).ok();
        let known = raw.and_then(|raw| Some((raw.app?, raw)));
        let Some((app, raw)) = known else {
            // Not in the mission file. It was sent all the same.
            self.revisions.packets += 1;
            match packets().read(&bytes) {
                Ok(reading) => {
                    self.traffic.count(t, None, &bytes, &reading);
                    self.packets.log(t, None, "Command".into(), bytes, &reading, &mut self.ids);
                }
                Err(_) => self.packets.log_unreadable(t, bytes, &mut self.ids),
            }
            return;
        };
        let id = self.record_raw(id, raw, app, t);
        if let (Some(id), Some(by)) = (id, by) {
            self.commands.sign(id, by);
        }
    }

    fn observe_run(&mut self, received: &Received) {
        let text = String::from_utf8_lossy(&received.bytes);
        if let Some(run) = Run::read(&text) {
            self.take_run(run);
        } else if let Some(raised) = Raised::read(&text) {
            self.take_raised(raised, received.t);
        }
    }

    /// Something about a run has changed, here or on the server.
    pub fn take_run(&mut self, run: Run) {
        self.revisions.activity += 1;
        self.runs.take(run);
    }

    /// An alert was raised, here or on the server.
    pub fn take_raised(&mut self, raised: Raised, t: f64) {
        self.report_alert(raised.condition.param, format!("Alert: {}", raised.text()), t);
        self.raised = (self.raised.0 + 1, Some((t, raised)));
    }

    fn observe_note(&mut self, received: &Received) {
        let text = String::from_utf8_lossy(&received.bytes);
        let (subsystem, text) = text.split_once('\n').unwrap_or(("", &text));
        let by = self.next_by.take();
        self.add_note(text.to_string(), Subsystem::by_key(subsystem), by, received.t);
    }

    pub fn note(&mut self, text: String, subsystem: Option<Subsystem>, now: f64) {
        let order = Order::Note(note_bytes(subsystem.map(|subsystem| subsystem.key), &text));
        if !self.source.order(self.ids.peek(), order) {
            self.add_note(text, subsystem, None, now);
        }
    }

    fn add_note(&mut self, text: String, subsystem: Option<Subsystem>, by: Option<String>, t: f64) {
        let id = self.ids.next();
        self.revisions.activity += 1;
        self.notes.push(Note { id, t, text, subsystem, by });
    }

    /// Records an alert that the user asked for.
    pub fn report_alert(&mut self, param: Param, text: String, now: f64) {
        self.raise(now, param, Severity::Medium, text);
    }

    // ---- questions

    /// Worst health on a subsystem. A subsystem that sends nothing is stale.
    pub fn subsystem_health(&self, subsystem: Subsystem) -> Health {
        // A value that is only sent when it changes may never have been sent.
        let is_due = |p: &Param| self.history.usual_pause(*p).is_finite() || self.health.of(*p) != Health::Stale;
        subsystem.params().filter(is_due).map(|p| self.health.of(p)).max().unwrap_or(Health::Stale)
    }

    /// How a parameter moved since the last commands to any subsystem.
    pub fn effect_on(&self, param: Param) -> Option<Effect> {
        effect::find(&self.history, &self.commands, param)
    }
}

fn usual_periods() -> Table<Report, u32> {
    let mut periods = Table::filled(|| 1);
    Report::all().for_each(|report| periods[report] = report.period);
    periods
}

/// Reads the arguments of a command that changes how often a report is sent.
pub fn period_change(app: App, args: &[String]) -> Option<(Report, u32)> {
    let number = |i: usize| args.get(i).and_then(|a| a.parse::<f64>().ok()).map(|n| n.round() as u32);
    let (wanted, period) = (number(0)?, number(1)?.max(1));
    let report = Report::all().find(|r| r.app == app && u32::from(r.number) == wanted)?;
    Some((report, period))
}

fn failed_label(stage: Stage) -> &'static str {
    match stage {
        Stage::Accepted => "Acceptance failed",
        Stage::Started => "Start failed",
        Stage::Progress => "Progress failed",
        Stage::Completed => "Completion failed",
    }
}

/// Whether a packet went up or down, for lists.
pub fn direction_label(direction: Direction) -> &'static str {
    match direction {
        Direction::Command => "TC",
        Direction::Telemetry => "TM",
    }
}

/// The first bytes of a command packet, which name it in its reports.
fn request_id(packet: &[u8]) -> [u8; 4] {
    packet.get(..PRIMARY_LEN).and_then(|head| head.first_chunk().copied()).unwrap_or_default()
}
