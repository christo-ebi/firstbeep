//! Which packet carries what, in the standard in use. Each standard's rules are
//! in [`super::standards`]; these functions ask the one that is chosen.

use firstbeep_proto::{
    Direction, MessageKey, PartSizes, PrimaryHeader, Reading, Severity, Stage, Standard, TelemetryPacket,
};

use super::standards::{self, cfs, pus};
pub use super::standards::{EventSource, Explained, Profile, Reference, profile_of};
use super::{App, Command, Operation, Param, Report, ScheduleOperation, mission, standard};

/// The rules of the standard in use.
pub fn profile() -> &'static dyn Profile {
    profile_of(standard())
}

pub fn report_key(report: Report) -> MessageKey {
    profile().report_key(report)
}

pub fn report_of(key: &MessageKey) -> Option<Report> {
    mission().report(key)
}

pub fn command_key(command: Command) -> MessageKey {
    profile().command_key(command)
}

/// Fixed bytes before the arguments. Deleting from the schedule names one
/// request: a count of one, then the source ID of this ground system.
pub fn command_prefix(command: Command) -> &'static [u8] {
    match command.operation {
        Operation::Schedule(ScheduleOperation::Delete) => &[1, 0, 1],
        _ => &[],
    }
}

pub fn app_of(key: &MessageKey) -> Option<App> {
    profile().app_of(key)
}

pub fn is_apid_of_app(direction: Direction) -> bool {
    profile().is_apid_of_app(direction)
}

/// Whether a packet is of an app that the mission file does not have. Its
/// contents are not known, and so a checksum that does not fit proves nothing.
/// Never true where an APID does not stand for an app.
pub fn is_foreign(packet: &[u8]) -> bool {
    let header = PrimaryHeader::read(packet).filter(|header| header.length == packet.len());
    header.is_some_and(|h| is_apid_of_app(h.direction) && App::all().all(|app| app.apid != h.apid))
}

pub fn foreign_name(apid: u16) -> String {
    format!("Packet of APID 0x{apid:03X}")
}

pub fn event_app_name(app: App) -> String {
    cfs::event_app_name(app)
}

pub fn event_id(param: Param, severity: Severity) -> u32 {
    profile().event_id(param, severity)
}

pub fn address(app: App) -> String {
    profile().address(app)
}

pub fn describe(packet: &[u8], reading: &Reading) -> String {
    standards::describe(profile(), packet, reading)
}

pub fn test_reply_key(app: App) -> Option<MessageKey> {
    profile().test_reply_key(app)
}

pub fn schedule_report_key() -> Option<MessageKey> {
    pus::schedule_report_key()
}

pub fn stage_report_name(stage: Stage, ok: bool) -> &'static str {
    profile().stage_report_name(stage, ok)
}

pub fn stage_label(stage: Stage) -> &'static str {
    profile().stage_label(stage)
}

pub fn verification_name() -> &'static str {
    profile().verification_name()
}

pub const SCHEDULE_NAME: &str = "ST[11]";

pub fn services(app: App) -> Vec<(String, &'static str)> {
    profile().services(app)
}

/// The text of a failure code in the mission file.
pub fn failure_text(number: Option<u16>) -> String {
    let Some(number) = number else { return "Refused, without a reason".into() };
    let known = mission().failures.iter().find(|(code, _)| *code == number);
    known.map_or_else(|| format!("Failure code {number}"), |(_, text)| (*text).into())
}

/// What comes before the values in the data of a report.
pub fn report_prefix(accepted: u8, refused: u8) -> Vec<u8> {
    profile().report_prefix(accepted, refused)
}

/// Whole length of a report's packet in some standard.
pub fn report_length(standard: Standard, report: Report) -> Option<PartSizes> {
    let profile = profile_of(standard);
    let data = vec![0; report.value_bytes() + profile.report_prefix(0, 0).len()];
    let key = profile.report_key(report);
    let packet = standard.packets().encode_telemetry(&TelemetryPacket { key, count: 0, time: 0.0, data: &data });
    standard.packets().read(&packet.ok()?).ok().map(|reading| reading.sizes)
}

/// Where the values of a report start in its packet.
pub fn values_start(reading: &Reading) -> usize {
    reading.data.start + profile().report_prefix(0, 0).len()
}

pub fn command_counters(packet: &[u8], reading: &Reading) -> Option<(u8, u8)> {
    profile().command_counters(packet, reading)
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use firstbeep_proto::EventReport;

    use super::*;
    use crate::mission::{Command, use_standard};

    #[test]
    fn every_message_has_a_key_of_its_own_in_every_standard() {
        for standard in Standard::ALL {
            use_standard(standard);
            let keys: Vec<MessageKey> =
                Report::all().map(report_key).chain(Command::offered().map(command_key)).collect();
            assert_eq!(keys.iter().collect::<HashSet<_>>().len(), keys.len(), "{standard:?}");
            assert!(
                Report::all().all(|r| report_of(&report_key(r)) == Some(r) && app_of(&report_key(r)) == Some(r.app))
            );
            assert!(Command::offered().all(|c| app_of(&command_key(c)) == Some(c.app)));
        }
    }

    #[test]
    fn events_lead_back_to_their_parameter() {
        for standard in Standard::ALL {
            use_standard(standard);
            for param in Param::all() {
                let report = EventReport {
                    id: event_id(param, Severity::Medium),
                    severity: Some(Severity::Medium),
                    app: Some(event_app_name(param.app)),
                    native: None,
                    text: String::new(),
                };
                let source = profile().event_source(&report, app_of_event(&report));
                assert_eq!((source.param, source.app), (Some(param), Some(param.app)), "{standard:?}");
            }
        }
    }

    fn app_of_event(report: &EventReport) -> Option<App> {
        let key = MessageKey { direction: Direction::Telemetry, apid: 0, code: report.id, item: None };
        app_of(&key)
    }

    #[test]
    fn events_from_nowhere_are_kept_and_not_given_to_another_app() {
        let stray = |standard, app: Option<&str>| {
            use_standard(standard);
            let report =
                EventReport { id: 1, severity: None, app: app.map(String::from), native: None, text: String::new() };
            profile().event_source(&report, None)
        };
        // In cFS the ID belongs to the app that signs the event.
        let source = stray(Standard::Cfs, Some("SAMPLE_APP"));
        assert_eq!((source.app, source.param, source.severity), (None, None, Severity::Medium));
        let source = stray(Standard::FPrime, None);
        assert_eq!((source.app, source.label), (None, "Not in dictionary"));
    }

    #[test]
    fn apps_provide_the_services_their_commands_use() {
        for command in Command::all() {
            let service = (command_key(command).code >> 8) as u8;
            assert!(command.app.services.contains(&service), "{command:?}");
        }
    }
}
