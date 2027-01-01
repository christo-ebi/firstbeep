//! ECSS PUS-C: one APID per app, with a service and subtype in each packet.

use firstbeep_proto::{Direction, EventReport, MessageKey, Reading, Severity, Stage};

use super::{EventSource, Explained, Profile, by_apid, param_numbered};
use crate::mission::table::Key;
use crate::mission::{App, Command, Operation, Param, Report, ScheduleOperation, mission};

/// PUS service and subtype as one number.
const fn pus(service: u8, subtype: u8) -> u32 {
    (service as u32) << 8 | subtype as u32
}

const HOUSEKEEPING: u32 = pus(3, 25);
const TEST_REPLY: u32 = pus(17, 2);
const SCHEDULE_REPORT: u32 = pus(11, 13);

/// Key of the report about the on-board schedule, which only PUS has.
pub(in crate::mission) fn schedule_report_key() -> Option<MessageKey> {
    let apid = mission().scheduler?.apid;
    Some(MessageKey { direction: Direction::Telemetry, apid, code: SCHEDULE_REPORT, item: None })
}

pub(super) struct Pus;

impl Profile for Pus {
    fn report_key(&self, report: Report) -> MessageKey {
        let item = Some(report.number.into());
        MessageKey { direction: Direction::Telemetry, apid: report.app.apid, code: HOUSEKEEPING, item }
    }

    fn command_key(&self, command: Command) -> MessageKey {
        let (code, item) = match command.operation {
            Operation::ConnectionTest => (pus(17, 1), None),
            Operation::Function(number) => (pus(8, 1), Some(number)),
            Operation::Request { service, subtype } => (pus(service, subtype), None),
            Operation::ReportPeriod => (pus(3, 31), None),
            Operation::Schedule(ScheduleOperation::Enable) => (pus(11, 1), None),
            Operation::Schedule(ScheduleOperation::Disable) => (pus(11, 2), None),
            Operation::Schedule(ScheduleOperation::Reset) => (pus(11, 3), None),
            Operation::Schedule(ScheduleOperation::Delete) => (pus(11, 5), None),
            Operation::Schedule(ScheduleOperation::Report) => (pus(11, 17), None),
        };
        MessageKey { direction: Direction::Command, apid: command.app.apid, code, item }
    }

    fn app_of(&self, key: &MessageKey) -> Option<App> {
        by_apid(key.apid)
    }

    fn is_apid_of_app(&self, _: Direction) -> bool {
        true
    }

    fn address(&self, app: App) -> String {
        format!("APID 0x{:03X}", app.apid)
    }

    fn describe_other(&self, packet: &[u8], reading: &Reading) -> Option<String> {
        match reading.key.code {
            TEST_REPLY => Some("Connection test reply".into()),
            SCHEDULE_REPORT => {
                let waiting = packet.get(reading.data.start).copied().unwrap_or(0);
                Some(format!("Schedule report, {waiting} waiting"))
            }
            _ => None,
        }
    }

    fn test_reply_key(&self, app: App) -> Option<MessageKey> {
        Some(MessageKey { direction: Direction::Telemetry, apid: app.apid, code: TEST_REPLY, item: None })
    }

    fn services(&self, app: App) -> Vec<(String, &'static str)> {
        let name = |service: u8| match service {
            1 => "Request verification",
            3 => "Housekeeping",
            5 => "Event reporting",
            8 => "Function management",
            11 => "Time-based scheduling",
            17 => "Connection test",
            _ => "",
        };
        app.services.iter().map(|s| (format!("ST[{s:02}]"), name(*s))).collect()
    }

    fn stage_report_name(&self, stage: Stage, ok: bool) -> &'static str {
        match (stage, ok) {
            (Stage::Accepted, true) => "TM[1,1]",
            (Stage::Accepted, false) => "TM[1,2]",
            (Stage::Started, true) => "TM[1,3]",
            (Stage::Started, false) => "TM[1,4]",
            (Stage::Progress, true) => "TM[1,5]",
            (Stage::Progress, false) => "TM[1,6]",
            (Stage::Completed, true) => "TM[1,7]",
            (Stage::Completed, false) => "TM[1,8]",
        }
    }

    fn verification_name(&self) -> &'static str {
        "ST[01]"
    }

    fn event_source(&self, event: &EventReport, app: Option<App>) -> EventSource {
        // IDs belong to the app that sent the event: two apps can use the same.
        let numbered = param_numbered(event.id).filter(|p| app.is_none_or(|app| p.app == app));
        let defined = mission().event(app, event.id).and_then(|e| e.shows);
        let param = defined.or(numbered).or(app.map(App::hero));
        let severity = event.severity.unwrap_or(Severity::Info);
        EventSource { app: app.or(param.map(|p| p.app)), param, severity, label: severity.label() }
    }

    fn event_id(&self, param: Param, _: Severity) -> u32 {
        param.index() as u32 + 1
    }

    fn events_help(&self) -> &'static [Explained] {
        &[
            ("High. ", "TM[5,4], high severity anomaly."),
            ("Medium. ", "TM[5,3], medium severity anomaly."),
            ("Low. ", "TM[5,2], low severity anomaly."),
            ("Info. ", "TM[5,1], informative event."),
        ]
    }
}
