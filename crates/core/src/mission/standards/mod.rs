//! How this mission and this ground system deal with each packet standard:
//! the numbers messages are given, how results and events are read, and the
//! words shown to the user.
//!
//! One file per standard. To add a standard, implement
//! `PacketStandard` in the packet crate, then [`Profile`] in a file here, and
//! list it in [`profile_of`]. Nothing outside these folders asks which standard
//! is in use. Byte layouts stay in the packet crate.

pub(super) mod cfs;
mod fprime;
pub(super) mod pus;

use crate::wire;
use firstbeep_proto::{Direction, EventReport, MessageKey, MessageKind, Reading, Request, Severity, Stage, Standard};

use super::{App, Command, Param, Report, mission};

/// A name and what it means, for the "?" popovers.
pub type Explained = (&'static str, &'static str);

/// Where an event from the spacecraft belongs, and how serious it is.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct EventSource {
    /// None where nothing tells which app sent it.
    pub app: Option<App>,
    /// Parameter that shows best what happened.
    pub param: Option<Param>,
    pub severity: Severity,
    /// The severity, as the standard calls it.
    pub label: &'static str,
}

/// How a report about a command names it.
pub struct Reference {
    pub request: Request,
    /// Stage the report is made for.
    pub stage: Stage,
}

pub trait Profile: Sync {
    // ---- the numbers of the mission's messages

    fn report_key(&self, report: Report) -> MessageKey;
    fn command_key(&self, command: Command) -> MessageKey;
    /// The app a message belongs to, if its key tells.
    fn app_of(&self, key: &MessageKey) -> Option<App>;

    /// Whether an APID stands for an app.
    fn is_apid_of_app(&self, direction: Direction) -> bool;
    /// Where commands to an app are sent, for people.
    fn address(&self, app: App) -> String;

    /// Name of a message that is neither a report, an event nor a command.
    fn describe_other(&self, _packet: &[u8], _reading: &Reading) -> Option<String> {
        None
    }

    /// Key of the answer to a connection test, where the standard defines one.
    fn test_reply_key(&self, _app: App) -> Option<MessageKey> {
        None
    }

    /// Services of an app, with their names.
    fn services(&self, _app: App) -> Vec<(String, &'static str)> {
        vec![]
    }

    // ---- reports about commands

    /// The packet that reports a stage, as it is called in the standard.
    fn stage_report_name(&self, stage: Stage, ok: bool) -> &'static str;
    fn verification_name(&self) -> &'static str;

    fn stage_label(&self, stage: Stage) -> &'static str {
        stage.label()
    }

    /// How a command is accepted or refused, where it cannot be told from the
    /// stages alone.
    fn command_help(&self) -> &'static [Explained] {
        &[]
    }

    /// The number a failure report carries for one of the mission's refusals.
    fn refusal_number(&self, number: u16) -> u16 {
        number
    }

    /// How a simulated report names its command.
    fn reference(&self, id: [u8; 4], _opcode: u32, stage: Stage, _is_refused: bool) -> Reference {
        Reference { request: Request::Packet(id), stage }
    }

    /// Bytes before the values of a housekeeping report.
    fn report_prefix(&self, _accepted: u8, _refused: u8) -> Vec<u8> {
        vec![]
    }

    /// How many commands an app has accepted and refused, if its reports say.
    fn command_counters(&self, _packet: &[u8], _reading: &Reading) -> Option<(u8, u8)> {
        None
    }

    // ---- events

    /// A severity by the name a mission file gives it. None where the packet
    /// says how serious an event is.
    fn severity_named(&self, _name: &str) -> Option<(Severity, &'static str)> {
        None
    }

    /// Where an event belongs. `app` is what the key of the packet told.
    fn event_source(&self, event: &EventReport, app: Option<App>) -> EventSource;
    /// ID of an event about a parameter, for the simulator.
    fn event_id(&self, param: Param, severity: Severity) -> u32;
    fn events_help(&self) -> &'static [Explained];

    /// What a level is called in events that subsystems send.
    fn level_name(&self, level: Severity) -> &'static str {
        level.label()
    }

    /// Levels that events can have.
    fn severities(&self) -> &'static [Severity] {
        &Severity::ALL
    }
}

pub fn profile_of(standard: Standard) -> &'static dyn Profile {
    match standard {
        Standard::Pus => &pus::Pus,
        Standard::Cfs => &cfs::Cfs,
        Standard::FPrime => &fprime::FPrime,
    }
}

/// The app that has this APID.
fn by_apid(apid: u16) -> Option<App> {
    App::all().find(|a| a.apid == apid)
}

/// The number of a command that is a function of its app.
fn function_number(command: Command) -> Option<u32> {
    match command.operation {
        super::Operation::Function(number) => Some(number),
        _ => None,
    }
}

/// The parameter that an event of the demonstration is about: they are numbered
/// from 1.
fn param_numbered(number: u32) -> Option<Param> {
    let index = (number as usize).checked_sub(1).filter(|_| mission().events_by_param)?;
    Param::all().nth(index)
}

/// Name of a message, when nothing more is known than its packet.
pub(super) fn describe(profile: &dyn Profile, packet: &[u8], reading: &Reading) -> String {
    match reading.kind {
        MessageKind::Housekeeping => {
            let reports = wire::reports_in(packet, reading);
            match reports.as_slice() {
                [] => "Unknown report".into(),
                [(report, _)] => report.name.into(),
                [(report, _), more @ ..] => format!("{} and {} more", report.name, more.len()),
            }
        }
        MessageKind::Event => "Event".into(),
        MessageKind::CommandReport => "Command report".into(),
        MessageKind::Command => "Command".into(),
        MessageKind::File => "File data".into(),
        MessageKind::Idle => "Idle".into(),
        MessageKind::Other => profile.describe_other(packet, reading).unwrap_or_else(|| "Unknown message".into()),
    }
}
