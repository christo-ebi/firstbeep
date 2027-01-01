//! F´: components share packet types, opcodes and IDs tell them apart, the
//! command dispatcher reports on commands, and the dictionary says how serious
//! an event is.

use firstbeep_proto::{Direction, EventReport, MessageKey, Request, Severity, Stage};

use super::{EventSource, Explained, Profile, Reference, function_number};
use crate::mission::table::Key;
use crate::mission::{App, Command, Param, Report, mission};

/// Packet type of telemetry that is sent in packets.
const PACKETS: u16 = 4;
/// Packet type of telemetry that is sent as single channels.
const CHANNELS: u16 = 1;
/// Events about parameters start here, above the component's base ID.
const EVENTS_AT: u32 = 0x100;
/// Room for each parameter's events, one per severity.
const EVENT_STEP: u32 = 0x10;

/// Most numbers that belong to one component.
const COMPONENT_SIZE: u32 = 0x1000;

/// Opcodes, event and channel IDs of one component start at its base.
fn base(app: App) -> u32 {
    app.base.unwrap_or((app.index() as u32 + 1) * 0x1000)
}

fn component(id: u32) -> Option<App> {
    // A component's numbers start at its base and end where the next one starts.
    App::all().filter(|a| (base(*a)..base(*a).saturating_add(COMPONENT_SIZE)).contains(&id)).max_by_key(|a| base(*a))
}

/// The severities of `Fw::LogSeverity`, as F´ names them.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum LogSeverity {
    Fatal,
    WarningHi,
    WarningLo,
    Command,
    ActivityHi,
    ActivityLo,
    Diagnostic,
}

impl LogSeverity {
    const ALL: [LogSeverity; 7] = [
        LogSeverity::Fatal,
        LogSeverity::WarningHi,
        LogSeverity::WarningLo,
        LogSeverity::Command,
        LogSeverity::ActivityHi,
        LogSeverity::ActivityLo,
        LogSeverity::Diagnostic,
    ];

    fn name(self) -> &'static str {
        match self {
            LogSeverity::Fatal => "FATAL",
            LogSeverity::WarningHi => "WARNING_HI",
            LogSeverity::WarningLo => "WARNING_LO",
            LogSeverity::Command => "COMMAND",
            LogSeverity::ActivityHi => "ACTIVITY_HI",
            LogSeverity::ActivityLo => "ACTIVITY_LO",
            LogSeverity::Diagnostic => "DIAGNOSTIC",
        }
    }

    fn level(self) -> Severity {
        match self {
            LogSeverity::Fatal => Severity::High,
            LogSeverity::WarningHi => Severity::Medium,
            LogSeverity::WarningLo => Severity::Low,
            _ => Severity::Info,
        }
    }

    /// The one the simulator sends for a level.
    fn of(level: Severity) -> LogSeverity {
        match level {
            Severity::High => LogSeverity::Fatal,
            Severity::Medium => LogSeverity::WarningHi,
            Severity::Low => LogSeverity::WarningLo,
            Severity::Info => LogSeverity::ActivityHi,
        }
    }
}

/// The demonstration's dictionary, which follows a rule.
fn by_rule(id: u32) -> Option<(Param, LogSeverity)> {
    if !mission().events_by_param {
        return None;
    }
    let offset = (id & 0xFFF).checked_sub(EVENTS_AT)?;
    let param = Param::all().nth((offset / EVENT_STEP) as usize)?;
    let severity = LogSeverity::ALL.get((offset % EVENT_STEP) as usize)?;
    (component(id) == Some(param.app)).then_some((param, *severity))
}

pub(super) struct FPrime;

impl Profile for FPrime {
    fn report_key(&self, report: Report) -> MessageKey {
        let by_rule = || report.app.index() as u32 * 10 + u32::from(report.number);
        let code = report.code.unwrap_or_else(by_rule);
        let apid = if report.is_channel { CHANNELS } else { PACKETS };
        MessageKey { direction: Direction::Telemetry, apid, code, item: None }
    }

    fn command_key(&self, command: Command) -> MessageKey {
        let by_rule = || base(command.app) + function_number(command).unwrap_or(0);
        let code = command.code.unwrap_or_else(by_rule);
        MessageKey { direction: Direction::Command, apid: 0, code, item: None }
    }

    fn app_of(&self, key: &MessageKey) -> Option<App> {
        match key.direction {
            Direction::Command => component(key.code),
            Direction::Telemetry => mission().report(key).map(|r| r.app).or_else(|| component(key.code)),
        }
    }

    fn is_apid_of_app(&self, _: Direction) -> bool {
        false
    }

    fn address(&self, app: App) -> String {
        format!("base ID 0x{:04X}", base(app))
    }

    fn stage_report_name(&self, stage: Stage, ok: bool) -> &'static str {
        match (stage, ok) {
            (Stage::Completed | Stage::Progress, true) => "OpCodeCompleted",
            (Stage::Completed | Stage::Progress, false) => "OpCodeError",
            (_, true) => "OpCodeDispatched",
            (_, false) => "InvalidCommand",
        }
    }

    fn verification_name(&self) -> &'static str {
        "CmdDispatcher"
    }

    fn stage_label(&self, stage: Stage) -> &'static str {
        if stage == Stage::Started { "Dispatched" } else { stage.label() }
    }

    fn command_help(&self) -> &'static [Explained] {
        &[
            ("Sent by. ", "The command dispatcher, as events that name the opcode."),
            ("Dispatched. ", "OpCodeDispatched: passed to the component that owns it."),
            ("Completed. ", "OpCodeCompleted."),
            ("Refused. ", "InvalidCommand: no component has the opcode. OpCodeError: it failed, with why."),
            ("Which command. ", "Only the opcode is named, so the oldest one waiting is taken."),
            ("Not confirmed. ", "F´ lost track of the command, so nothing is known about it."),
        ]
    }

    /// `Fw.CmdResponse`: 1 invalid opcode, 2 validation error, 4 execution
    /// error. The mission's refusals are numbered from 1, 4 being "not now".
    fn refusal_number(&self, number: u16) -> u16 {
        match number {
            1 => 1,
            4 => 2,
            _ => 4,
        }
    }

    /// Names the opcode. A component refuses with its response at the end.
    fn reference(&self, _: [u8; 4], opcode: u32, stage: Stage, is_refused: bool) -> Reference {
        const UNKNOWN_OPCODE_AT: Stage = Stage::Accepted;
        let stage = if is_refused && stage != UNKNOWN_OPCODE_AT { Stage::Completed } else { stage };
        Reference { request: Request::Opcode(opcode), stage }
    }

    fn event_source(&self, event: &EventReport, app: Option<App>) -> EventSource {
        // What the dictionary does not list may be serious, so it is not played down.
        let unknown = (Severity::Medium, "Not in dictionary");
        if let Some(defined) = mission().event(None, event.id) {
            let (severity, label) = defined.severity.unwrap_or(unknown);
            let param = defined.shows.unwrap_or(defined.app.hero());
            return EventSource { app: Some(defined.app), param: Some(param), severity, label };
        }
        let known = by_rule(event.id);
        let app = known.map(|(p, _)| p.app).or(app);
        let param = known.map(|(p, _)| p).or(app.map(App::hero));
        let (severity, label) = known.map_or(unknown, |(_, s)| (s.level(), s.name()));
        EventSource { app, param, severity, label }
    }

    fn severity_named(&self, name: &str) -> Option<(Severity, &'static str)> {
        let found = LogSeverity::ALL.into_iter().find(|s| s.name() == name)?;
        Some((found.level(), found.name()))
    }

    fn event_id(&self, param: Param, severity: Severity) -> u32 {
        let kind = LogSeverity::of(severity) as u32;
        base(param.app) + EVENTS_AT + param.index() as u32 * EVENT_STEP + kind
    }

    fn events_help(&self) -> &'static [Explained] {
        &[
            ("FATAL. ", "Red."),
            ("WARNING_HI. ", "Amber."),
            ("WARNING_LO. ", "Blue."),
            ("ACTIVITY. ", "ACTIVITY, COMMAND and DIAGNOSTIC events. Grey, and filtered together."),
            ("Dictionary. ", "An F´ event carries only its ID. The dictionary gives its severity."),
            ("Not in dictionary. ", "The event is still listed, with WARNING_HI, since it may be serious."),
        ]
    }

    fn level_name(&self, level: Severity) -> &'static str {
        match level {
            Severity::High => "FATAL",
            Severity::Medium => "WARNING_HI",
            Severity::Low => "WARNING_LO",
            Severity::Info => "ACTIVITY",
        }
    }
}
