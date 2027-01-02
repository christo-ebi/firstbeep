use firstbeep_proto::packet::next_count;
use firstbeep_proto::{Ack, CommandReport, Failure, PrimaryHeader, Request, Stage, Stages};

use super::request_id;
use crate::bounded::Bounded;
use crate::format;
use crate::language::CommandRequest;
use crate::limits;
use crate::mission::messages::stage_label;
use crate::mission::{App, Command, Param, ScheduleOperation, packets};

/// Seconds a command may go unanswered, since it was sent or last reported on.
pub const TIMEOUT: f64 = 10.0;
/// First sequence count of a session, as for the server.
const FIRST_COUNT: u16 = 0;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Outcome {
    Running,
    /// Reported as completed.
    Done,
    Failed,
    TimedOut,
    /// Sent, but the spacecraft was not asked, or is not able, to report that
    /// it completed.
    Unconfirmed,
}

/// Where a command came from.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Command,
    /// Bytes that are not in the mission database.
    Raw,
    /// Put the scheduled activity with this number on board.
    Schedule(u32),
    /// Released on board from the activity with this number.
    Released(u32),
    /// Stopped on the ground, for example by a time tag in the past.
    NotSent,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct StageReport {
    pub t: f64,
    pub ok: bool,
}

#[derive(Clone, PartialEq, Debug)]
pub struct SentCommand {
    /// Unique, unlike the sequence count, which starts again after 16,383.
    pub id: u32,
    pub count: u16,
    pub t: f64,
    /// When the last report about it came, also if it was one that had come before.
    pub(super) heard: f64,
    pub app: App,
    pub kind: Kind,
    /// None for a raw packet that is not in the database.
    pub command: Option<Command>,
    pub args: Vec<String>,
    /// The command line that was sent.
    pub text: String,
    /// Reports to expect.
    pub ack: Ack,
    pub stages: Stages<Option<StageReport>>,
    pub outcome: Outcome,
    /// Why it failed.
    pub reason: Option<String>,
    /// Who sent it, if the recording says so.
    pub by: Option<String>,
    request: [u8; 4],
    opcode: u32,
    /// Given to the server. Whether it was sent is not known yet.
    pub(super) is_ordered: bool,
    /// Ordered on a connection that broke before the answer came.
    is_cut_off: bool,
    /// cFS: reports since it was sent in which no counter had moved.
    unmoved: u8,
}

impl SentCommand {
    pub fn left_the_ground(&self) -> bool {
        self.kind != Kind::NotSent
    }

    pub fn path(&self) -> String {
        match (self.kind, self.command) {
            (Kind::Schedule(_), _) => format!("Schedule {}", self.text.split(' ').next().unwrap_or_default()),
            (_, Some(command)) => command.path(),
            (_, None) => format!("{} raw packet", self.app.label()),
        }
    }

    pub fn title(&self) -> &'static str {
        match (self.kind, self.command) {
            (Kind::Schedule(_), _) => "Schedule a command",
            (_, Some(command)) => command.title,
            (_, None) => "Raw packet",
        }
    }

    /// Parameter to look at afterwards.
    pub fn shows(&self) -> Param {
        match (self.kind, self.command) {
            (Kind::Schedule(_), _) => scheduled_param().unwrap_or(self.app.hero()),
            (_, Some(command)) => command.shows,
            (_, None) => self.app.hero(),
        }
    }

    /// The report that should come next.
    pub fn next_stage(&self) -> Option<Stage> {
        Stage::ALL.into_iter().find(|s| self.ack.asks(*s) && self.stages.get(*s).is_none())
    }

    fn last_stage(&self) -> Option<Stage> {
        Stage::ALL.into_iter().rev().find(|s| self.stages.get(*s).is_some())
    }

    /// When it was sent, or the last report about it arrived.
    /// Nothing at all has come back.
    pub fn is_unheard(&self) -> bool {
        self.last_stage().is_none()
    }

    fn last_heard(&self) -> f64 {
        self.t.max(self.heard)
    }

    /// Accepted, by a standard that reports nothing after that.
    pub fn is_accepted_only(&self) -> bool {
        let furthest = packets().capabilities().stages.last().copied();
        self.outcome == Outcome::Unconfirmed && self.reason.is_none() && self.last_stage() == furthest
    }

    pub fn summary(&self) -> String {
        match self.outcome {
            Outcome::Running if self.is_ordered => "Sending".into(),
            Outcome::Running => self.last_stage().map_or("Waiting for the first report", stage_label).into(),
            // Only the way into the schedule is completed, not the command.
            Outcome::Done if matches!(self.kind, Kind::Schedule(_)) => "On board, and waits for its time".into(),
            Outcome::Done => {
                let completed = self.stages.get(Stage::Completed).map_or(self.t, |r| r.t);
                format!("Completed in {:.1} s", completed - self.t)
            }
            Outcome::Unconfirmed => {
                let chosen = packets().capabilities().choose_reports;
                let missing = if chosen { "Completion not requested" } else { "Completion is not reported" };
                match (self.last_stage(), &self.reason) {
                    (_, Some(reason)) => reason.clone(),
                    (Some(stage), None) => format!("{}. {missing}", stage_label(stage)),
                    (None, None) => "Sent. No reports requested".into(),
                }
            }
            Outcome::Failed | Outcome::TimedOut => self.reason.clone().unwrap_or_else(|| "Failed".into()),
        }
    }

    fn fail(&mut self, reason: String) {
        (self.outcome, self.reason) = (Outcome::Failed, Some(reason));
    }

    /// Ends without knowing whether the command was done.
    fn give_up(&mut self, reason: String) {
        (self.outcome, self.reason) = (Outcome::Unconfirmed, Some(reason));
    }

    fn is_open(&self) -> bool {
        self.outcome == Outcome::Running
    }

    fn take(&mut self, stage: Stage, ok: bool, reason: String, t: f64) {
        // A report that comes again does not make the answer any later.
        let before = *self.stages.get(stage);
        self.heard = self.heard.max(t);
        *self.stages.get_mut(stage) = Some(before.filter(|report| report.ok == ok).unwrap_or(StageReport { t, ok }));
        if !ok {
            self.fail(reason);
        } else if stage == Stage::Completed {
            (self.outcome, self.reason) = (Outcome::Done, None);
        } else if self.is_open() && self.ack.last() == Some(stage) {
            self.outcome = Outcome::Unconfirmed;
        }
    }
}

/// The parameter that tells about the on-board schedule.
fn scheduled_param() -> Option<Param> {
    Command::scheduling(ScheduleOperation::Enable).map(|command| command.shows)
}

/// Commands sent in this session, oldest first, with what was heard of them.
pub struct CommandLog {
    commands: Bounded<SentCommand>,
    next_count: u16,
    /// cFS: last counts of accepted and refused commands per app.
    counters: std::collections::HashMap<App, (u8, u8)>,
}

/// The first report after a command may have been made before it arrived. By the
/// second one, an app has counted it if it ever does.
const PASSED_OVER: u8 = 2;

impl CommandLog {
    pub(super) fn new() -> Self {
        CommandLog {
            commands: Bounded::new(limits::COMMANDS),
            next_count: FIRST_COUNT,
            counters: std::collections::HashMap::new(),
        }
    }

    pub fn iter(&self) -> impl DoubleEndedIterator<Item = &SentCommand> {
        self.commands.iter()
    }

    pub fn get(&self, id: u32) -> Option<&SentCommand> {
        self.commands.iter().rev().find(|c| c.id == id)
    }

    /// Whether the server has yet to say what became of a command.
    pub fn has_orders(&self) -> bool {
        self.commands.iter().any(|command| command.is_ordered && command.is_open())
    }

    /// Older commands that are no longer kept.
    pub fn dropped(&self) -> u64 {
        self.commands.dropped()
    }

    /// Goes on after a command that the server has sent, perhaps for others.
    pub(super) fn follow(&mut self, packet: &[u8]) {
        if let Some(header) = PrimaryHeader::read(packet) {
            self.next_count = next_count(header.count);
        }
    }

    /// Sequence count of the next command.
    pub fn next_count(&self) -> u16 {
        self.next_count
    }

    pub(super) fn use_count(&mut self) {
        self.next_count = next_count(self.next_count);
    }

    pub(super) fn log(
        &mut self,
        id: u32,
        kind: Kind,
        app: App,
        request: Option<CommandRequest>,
        packet: &[u8],
        t: f64,
    ) {
        let reading = packets().read(packet).ok();
        let ack = reading.as_ref().map_or(Ack::NONE, |r| r.ack);
        let text = request.as_ref().map_or_else(|| format!("raw {}", format::hex(packet)), CommandRequest::text);
        let (command, args) = request.map_or((None, vec![]), |r| (Some(r.command), r.args));
        self.commands.push(SentCommand {
            id,
            count: reading.as_ref().map_or(0, |r| r.header.count),
            t,
            heard: t,
            app,
            kind,
            command,
            args,
            text,
            ack,
            stages: Stages::default(),
            // With no reports to wait for, only a failure would be heard of.
            outcome: if ack == Ack::NONE { Outcome::Unconfirmed } else { Outcome::Running },
            reason: None,
            by: None,
            request: request_id(packet),
            opcode: reading.map_or(0, |r| r.key.code),
            is_ordered: false,
            is_cut_off: false,
            unmoved: 0,
        });
    }

    /// Records what a server was asked to send. It is replaced once the packet
    /// has been sent.
    pub(super) fn log_ordered(&mut self, id: u32, kind: Kind, app: App, request: Option<CommandRequest>, t: f64) {
        self.log(id, kind, app, request, &[], t);
        if let Some(command) = self.commands.last_mut() {
            (command.is_ordered, command.outcome) = (true, Outcome::Running);
        }
    }

    /// The connection was made anew. What was ordered before gets no answer any more, but may
    /// have been sent.
    pub(super) fn lose_answers(&mut self) {
        self.commands.iter_mut().filter(|c| c.is_ordered).for_each(|c| c.is_cut_off = true);
    }

    /// An order with the same contents that the server could not answer any more.
    pub(super) fn unanswered_like(&self, request: &CommandRequest, t: f64) -> Option<u32> {
        /// The packet was sent at about the time of the order.
        const SENT: std::ops::Range<f64> = -2.0..10.0;
        let same = |c: &&SentCommand| {
            c.is_ordered
                && c.is_cut_off
                && c.command == Some(request.command)
                && c.args == request.args
                && SENT.contains(&(t - c.t))
        };
        self.commands.iter().find(same).map(|c| c.id)
    }

    /// Takes out an order whose packet is about to be logged.
    pub(super) fn replace_order(&mut self, id: u32) {
        self.commands.retain(|c| c.id != id);
    }

    /// Looks for a command with this packet that was taken for somebody else's,
    /// and lets it have the number of the order. Returns whether there was one.
    pub(super) fn adopt(&mut self, id: u32, packet: &[u8]) -> bool {
        let wanted = request_id(packet);
        let since = self.get(id).map_or(f64::INFINITY, |order| order.t - 1.0);
        let same = |c: &&mut SentCommand| !c.is_ordered && c.t >= since && c.request == wanted;
        let Some(found) = self.commands.iter_mut().rev().find(same) else { return false };
        found.id = id;
        // The order goes: its number now belongs to the command.
        self.commands.retain(|c| !(c.is_ordered && c.id == id));
        true
    }

    /// The server did not send it.
    pub(super) fn refuse(&mut self, id: u32, reason: String) {
        if let Some(command) = self.find(id) {
            command.kind = Kind::NotSent;
            command.fail(format!("Not sent. {reason}"));
        }
    }

    /// Records a command that was stopped before it was sent.
    pub(super) fn log_not_sent(&mut self, id: u32, request: CommandRequest, reason: String, t: f64) {
        let app = request.command.app;
        self.log(id, Kind::NotSent, app, Some(request), &[], t);
        if let Some(command) = self.commands.last_mut() {
            command.fail(reason);
        }
    }

    /// Shows the scheduled command and its exact time instead of the bytes.
    pub(super) fn name_schedule(&mut self, id: u32, mut request: CommandRequest, release: f64) {
        request.at = Some(crate::language::When::On(release));
        if let Some(command) = self.find(id) {
            command.text = request.text();
        }
    }

    pub(super) fn sign(&mut self, id: u32, by: String) {
        if let Some(command) = self.find(id) {
            command.by = Some(by);
        }
    }

    fn find(&mut self, id: u32) -> Option<&mut SentCommand> {
        self.commands.iter_mut().rev().find(|c| c.id == id)
    }

    /// Applies a report. Returns the command it was about.
    pub(super) fn take_report(&mut self, report: &CommandReport, failure: Failure, t: f64) -> Option<u32> {
        let sent = |c: &&mut SentCommand| c.left_the_ground() && !c.is_ordered;
        let command = match report.request {
            Request::Packet(request) => self.commands.iter_mut().rev().filter(sent).find(|c| c.request == request)?,
            // Several with the same opcode are answered in order.
            Request::Opcode(opcode) => {
                self.commands.iter_mut().filter(sent).find(|c| c.is_open() && c.opcode == opcode)?
            }
        };
        match failure {
            Failure::Unknown(reason) if !report.ok => command.give_up(reason),
            Failure::Unknown(reason) | Failure::Refused(reason) => command.take(report.stage, report.ok, reason, t),
        }
        Some(command.id)
    }

    /// cFS: an app reports only how many commands it has accepted and refused.
    /// Returns the commands that this decides.
    pub(super) fn count_changed(&mut self, app: App, now: (u8, u8), t: f64) -> Vec<u32> {
        let before = self.counters.insert(app, now);
        let waiting =
            self.commands.iter_mut().filter(|c| c.app == app && c.is_open() && c.left_the_ground() && !c.is_ordered);
        let mut waiting: Vec<_> = waiting.collect();
        let Some(before) = before else {
            // Later changes must not be taken for an answer to these.
            waiting.iter_mut().for_each(|c| c.give_up("Sent before the app had reported its counters".into()));
            return waiting.iter().map(|command| command.id).collect();
        };
        let accepted = usize::from(now.0.wrapping_sub(before.0));
        let refused = usize::from(now.1.wrapping_sub(before.1));
        if accepted + refused == 0 {
            waiting.iter_mut().for_each(|command| command.unmoved = command.unmoved.saturating_add(1));
            return vec![];
        }
        // An app may leave a command uncounted, such as one it does not know.
        // Those that were passed over come last.
        waiting.sort_by_key(|command| command.unmoved >= PASSED_OVER);
        // More than we are waiting for cannot come from our commands. The app
        // restarted, its counters were reset, or someone else is commanding.
        let has_jumped = accepted + refused > waiting.len();
        let mut decided = vec![];
        for command in waiting.into_iter().take(accepted + refused) {
            match (accepted, refused) {
                _ if has_jumped => {
                    command.give_up("The app's counters jumped or were reset, so the outcome is unknown".into());
                }
                (_, 0) => command.take(Stage::Accepted, true, String::new(), t),
                (0, _) => {
                    let reason = "Refused: the app's error counter went up. Its events may say why";
                    command.take(Stage::Accepted, false, reason.into(), t);
                }
                // Both counters moved, and nothing tells which command is which.
                _ => command.give_up(format!("{accepted} accepted and {refused} refused at the same time")),
            }
            decided.push(command.id);
        }
        decided
    }

    /// Gives up on commands that were not answered in time.
    pub(super) fn expire(&mut self, now: f64) -> Vec<u32> {
        let late = self.commands.iter_mut().filter(|c| c.is_open() && now - c.last_heard() > TIMEOUT);
        late.map(|command| {
            command.outcome = Outcome::TimedOut;
            command.reason = Some(if command.is_ordered {
                "The server did not answer. It may or may not have been sent".into()
            } else if let Some(stage) = command.last_stage() {
                format!("{}, and nothing after that for {TIMEOUT:.0} s. Not confirmed", stage_label(stage))
            } else {
                format!("No answer after {TIMEOUT:.0} s")
            });
            command.id
        })
        .collect()
    }
}

#[cfg(test)]
mod tests {
    use firstbeep_proto::{Request, Standard};

    use super::*;
    use crate::language::parse;
    use crate::mission::use_standard;
    use crate::wire;

    /// A log with `count` commands waiting, and the app they went to.
    fn send(log: &mut CommandLog, id: u32) -> App {
        let request = parse("EPS.SET_HEATER state=ON").unwrap();
        let app = request.command.app;
        let packet = wire::encode_command(&request, id as u16).unwrap();
        log.log(id, Kind::Command, app, Some(request), &packet, 0.0);
        app
    }

    /// Commands that wait for an answer, from an app with these counters.
    fn waiting(standard: Standard, count: u32, counters: (u8, u8)) -> (CommandLog, App) {
        use_standard(standard);
        let (app, mut log) = (parse("EPS.PING").unwrap().command.app, CommandLog::new());
        log.count_changed(app, counters, 0.0);
        (0..count).for_each(|id| assert_eq!(send(&mut log, id), app));
        (log, app)
    }

    fn outcomes(log: &CommandLog) -> Vec<Outcome> {
        log.iter().map(|c| c.outcome).collect()
    }

    #[test]
    fn a_counter_that_goes_up_answers_the_oldest_command() {
        for before in [5, 255] {
            let (mut log, app) = waiting(Standard::Cfs, 2, (before, 0));
            log.count_changed(app, (before.wrapping_add(1), 0), 1.0);
            assert_eq!(outcomes(&log), [Outcome::Unconfirmed, Outcome::Running]);
            assert_eq!(log.get(0).unwrap().summary(), "Accepted. Completion is not reported", "{before}");
            assert!(log.get(0).unwrap().is_accepted_only() && !log.get(1).unwrap().is_accepted_only());
        }
    }

    #[test]
    fn a_long_command_is_not_given_up_while_it_reports() {
        let (mut log, _) = waiting(Standard::Pus, 1, (0, 0));
        let request = Request::Packet(log.get(0).unwrap().request);
        let mut report = |stage, t| {
            let report = CommandReport { request, stage, ok: true, failure: None };
            log.take_report(&report, Failure::Refused(String::new()), t);
            log.expire(t + TIMEOUT - 1.0).len()
        };
        let reports = [(Stage::Accepted, 1.0), (Stage::Progress, 9.0), (Stage::Progress, 18.0)];
        assert!(reports.into_iter().all(|(stage, t)| report(stage, t) == 0));
        assert_eq!(log.expire(18.0 + TIMEOUT + 1.0), [0]);
    }

    #[test]
    fn counters_that_were_reset_accept_nothing() {
        for before in [(5, 0), (0, 3), (9, 4)] {
            let (mut log, app) = waiting(Standard::Cfs, 2, before);
            assert_eq!(log.count_changed(app, (0, 0), 1.0).len(), 2);
            for command in log.iter() {
                assert_eq!(command.outcome, Outcome::Unconfirmed, "{before:?}");
                assert!(command.stages.get(Stage::Accepted).is_none());
                assert!(command.summary().contains("reset"), "{}", command.summary());
            }
        }
    }

    /// NASA's sample app does not count a function code that it does not know.
    #[test]
    fn a_command_the_app_did_not_count_does_not_take_the_answer_of_the_next() {
        let (mut log, app) = waiting(Standard::Cfs, 1, (3, 0));
        log.count_changed(app, (3, 0), 1.0);
        log.count_changed(app, (3, 0), 2.0);
        send(&mut log, 1);
        assert_eq!(log.count_changed(app, (4, 0), 3.0), [1]);
        assert_eq!(outcomes(&log), [Outcome::Running, Outcome::Unconfirmed]);
        assert!(!log.get(0).unwrap().is_accepted_only() && log.get(1).unwrap().is_accepted_only());
    }

    #[test]
    fn a_command_from_before_the_first_report_takes_no_answer() {
        use_standard(Standard::Cfs);
        let mut log = CommandLog::new();
        let app = send(&mut log, 0);
        assert_eq!(log.count_changed(app, (1, 0), 1.0), [0]);
        send(&mut log, 1);
        assert_eq!(log.count_changed(app, (1, 1), 2.0), [1]);
        assert_eq!(outcomes(&log), [Outcome::Unconfirmed, Outcome::Failed]);
    }

    #[test]
    fn a_command_that_fprime_lost_track_of_has_not_failed() {
        let (mut log, _) = waiting(Standard::FPrime, 1, (0, 0));
        let request = Request::Opcode(log.get(0).unwrap().opcode);
        let report = CommandReport { request, stage: Stage::Completed, ok: false, failure: Some(7) };
        let failure = packets().failure(&report).unwrap();
        log.take_report(&report, failure, 1.0);
        let sent = log.get(0).unwrap();
        assert_eq!(sent.outcome, Outcome::Unconfirmed);
        assert!(sent.summary().contains("unknown"), "{}", sent.summary());
    }
}
