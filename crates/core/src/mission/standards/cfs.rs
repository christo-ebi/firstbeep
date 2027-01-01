//! NASA cFS: each message has an ID of its own, apps count the commands they
//! accept, and every event goes through cFE Event Services.

use firstbeep_proto::packet::{MAX_APID, u16_at};
use firstbeep_proto::{Direction, EventReport, MessageKey, MessageKind, Reading, Severity, Stage};

use super::{EventSource, Explained, Profile, by_apid, function_number, param_numbered};
use crate::mission::table::Key;
use crate::mission::{App, Command, Param, Report, mission};

/// An app's telemetry has message IDs of its own, this far apart.
const REPORT_STEP: u16 = 0x200;
/// Function 0 does nothing and 1 resets the counters, by convention.
const FIRST_FUNCTION: u32 = 2;

pub(super) struct Cfs;

/// The name an app signs its events with.
fn name_in_events(app: App) -> String {
    app.event_name.map_or_else(|| format!("{}_{}", app.subsystem.key, app.key), String::from)
}

impl Profile for Cfs {
    fn report_key(&self, report: Report) -> MessageKey {
        let by_rule = || report.app.apid.wrapping_add(REPORT_STEP.wrapping_mul(report.number));
        let apid = report.code.map_or_else(by_rule, |mid| mid as u16 & MAX_APID);
        MessageKey { direction: Direction::Telemetry, apid, code: 0, item: None }
    }

    fn command_key(&self, command: Command) -> MessageKey {
        let by_rule = || function_number(command).map_or(0, |n| (n + FIRST_FUNCTION).saturating_sub(1));
        let code = command.code.unwrap_or_else(by_rule);
        MessageKey { direction: Direction::Command, apid: command.app.apid, code, item: None }
    }

    fn app_of(&self, key: &MessageKey) -> Option<App> {
        match key.direction {
            Direction::Command => by_apid(key.apid),
            Direction::Telemetry => mission().report(key).map(|r| r.app),
        }
    }

    fn is_apid_of_app(&self, direction: Direction) -> bool {
        direction == Direction::Command
    }

    fn address(&self, app: App) -> String {
        format!("MID 0x{:04X}", 0x1800 | app.apid)
    }

    fn stage_report_name(&self, _: Stage, ok: bool) -> &'static str {
        if ok { "Command counter" } else { "Error counter" }
    }

    fn verification_name(&self) -> &'static str {
        "Counters"
    }

    fn command_help(&self) -> &'static [Explained] {
        &[
            ("Accepted. ", "The app's command counter went up."),
            ("Refused. ", "Its error counter went up."),
            ("Which command. ", "cFS does not say, so the oldest one waiting is taken."),
            (
                "Not confirmed. ",
                "Both counters moved, or they jumped or were reset, so nothing is known about the command.",
            ),
            ("Events. ", "Each app chooses its own. They may say why, but do not decide the result."),
            ("Completed. ", "Not reported. Check the value the command should change."),
        ]
    }

    /// Housekeeping starts with the counts of accepted and refused commands.
    fn report_prefix(&self, accepted: u8, refused: u8) -> Vec<u8> {
        vec![accepted, refused]
    }

    fn command_counters(&self, packet: &[u8], reading: &Reading) -> Option<(u8, u8)> {
        if reading.kind != MessageKind::Housekeeping {
            return None;
        }
        let [accepted, refused] = u16_at(packet, reading.data.start)?.to_be_bytes();
        Some((accepted, refused))
    }

    /// The event names its app. Its ID only means something within that app.
    fn event_source(&self, event: &EventReport, _: Option<App>) -> EventSource {
        let app = event.app.as_deref().and_then(|name| App::all().find(|a| name_in_events(*a) == name));
        let defined = app.and_then(|app| mission().event(Some(app), event.id)?.shows);
        let own = defined.or(param_numbered(event.id).filter(|p| Some(p.app) == app));
        // An event of a type cFE does not have is not played down.
        let severity = event.severity.unwrap_or(Severity::Medium);
        let label = event.native.unwrap_or("Unknown type");
        EventSource { app, param: own.or(app.map(App::hero)), severity, label }
    }

    fn event_id(&self, param: Param, _: Severity) -> u32 {
        param.index() as u32 + 1
    }

    fn events_help(&self) -> &'static [Explained] {
        &[
            ("Critical. ", "cFE event type 4. Red."),
            ("Error. ", "Type 3. Amber."),
            ("Information and Debug. ", "Types 2 and 1. Grey, and filtered together. cFS has no other levels."),
            ("Which app. ", "Read from the app name in the event. Each app has its own event IDs."),
            ("Unknown source. ", "No app of this mission has that name. The event is still listed."),
            ("Unknown type. ", "Listed with Error, since it may be serious."),
        ]
    }

    fn level_name(&self, level: Severity) -> &'static str {
        match level {
            Severity::High => "Critical",
            Severity::Medium => "Error",
            Severity::Low | Severity::Info => "Information",
        }
    }

    fn severities(&self) -> &'static [Severity] {
        &[Severity::High, Severity::Medium, Severity::Info]
    }
}

pub(in crate::mission) fn event_app_name(app: App) -> String {
    name_in_events(app)
}
