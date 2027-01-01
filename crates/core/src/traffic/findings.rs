use firstbeep_proto::{Direction, MessageKind};

use super::meter::{MessageTraffic, Stream, TrafficMeter};
use super::rate_text;
use super::view::{TrafficView, Window};
use crate::mission::messages::{app_of, report_key};
use crate::mission::{Origin, Report, Table};

/// Something about a message that is worth a look.
#[derive(Clone, PartialEq, Debug)]
pub struct Finding {
    pub stream: Option<Stream>,
    /// The message it is about.
    pub about: String,
    pub text: String,
    /// Bits per second that could be saved. 0 if it is about something else.
    pub saving: f64,
}

/// Shares and counts from which something is mentioned.
const MUCH_OVERHEAD: f64 = 0.5;
const MANY_REPEATS: f64 = 0.8;
const ENOUGH_PACKETS: u64 = 10;
/// Share by which a report may come more often than planned.
const TOLERANCE: f64 = 0.2;

/// Looks at everything that was counted. The largest possible saving comes
/// first.
pub fn findings(meter: &TrafficMeter, periods: &Table<Report, u32>, now: f64) -> Vec<Finding> {
    let view = TrafficView::new(meter, Window::OneHour, now);
    let mut found = vec![];
    for message in meter.messages().filter(|m| m.stream.direction() == Direction::Telemetry) {
        let rate = view.usage(message).rate();
        found.extend(mostly_overhead(message, rate));
        found.extend(repeats_itself(message, rate));
        found.extend(too_often(message, &view, periods));
        found.extend(unknown(message));
    }
    found.extend(never_seen(meter));
    found.sort_by(|a, b| b.saving.total_cmp(&a.saving));
    found
}

fn finding(message: &MessageTraffic, text: String, saving: f64) -> Finding {
    let app = message.app.map(|app| format!("{}, ", app.label())).unwrap_or_default();
    Finding { stream: Some(message.stream), about: format!("{app}{}", message.name), text, saving }
}

fn mostly_overhead(message: &MessageTraffic, rate: f64) -> Option<Finding> {
    let share = message.overhead_share();
    // Reports about commands and answers are short by nature.
    let can_change = matches!(message.kind, MessageKind::Housekeeping | MessageKind::File);
    let is_much = can_change && share >= MUCH_OVERHEAD && message.packets >= ENOUGH_PACKETS;
    is_much.then(|| {
        // Two sets of values in one packet need the overhead only once.
        let saving = rate * share / 2.0;
        let text = format!(
            "{:.0}% of its bytes are overhead. With two sets of values in each packet it would need {} less.",
            share * 100.0,
            rate_text(saving)
        );
        finding(message, text, saving)
    })
}

fn repeats_itself(message: &MessageTraffic, rate: f64) -> Option<Finding> {
    let share = message.repeats as f64 / message.packets.saturating_sub(1).max(1) as f64;
    let is_report = message.kind == MessageKind::Housekeeping;
    (is_report && share >= MANY_REPEATS && message.packets >= ENOUGH_PACKETS).then(|| {
        let saving = rate * share;
        let text = format!(
            "{:.0}% of the packets carry the same values as the one before. Sent only when something changes, it \
             would need {} less.",
            share * 100.0,
            rate_text(saving)
        );
        finding(message, text, saving)
    })
}

fn too_often(message: &MessageTraffic, view: &TrafficView, periods: &Table<Report, u32>) -> Option<Finding> {
    let report = message.report()?;
    let usage = view.usage(message);
    let expected = 1.0 / f64::from(periods[report]);
    (usage.packets >= ENOUGH_PACKETS && usage.packet_rate() > expected * (1.0 + TOLERANCE)).then(|| {
        let text =
            format!("Comes every {:.1} s, but {} s is planned.", 1.0 / usage.packet_rate().max(1e-9), periods[report]);
        finding(message, text, usage.rate() * (1.0 - expected / usage.packet_rate()))
    })
}

fn unknown(message: &MessageTraffic) -> Option<Finding> {
    let is_unknown = match message.stream {
        Stream::Message(key) => app_of(&key).is_none() && message.app.is_none() && message.kind == MessageKind::Other,
        Stream::Foreign(..) | Stream::Unreadable => true,
        _ => false,
    };
    is_unknown.then(|| finding(message, "Not in the mission database.".into(), 0.0))
}

/// Reports of connected subsystems that have not come even once.
fn never_seen(meter: &TrafficMeter) -> impl Iterator<Item = Finding> {
    let is_missing = |r: &Report| {
        !r.is_channel
            && r.app.subsystem.origin != Origin::Absent
            && meter.get(Stream::Message(report_key(*r))).is_none()
    };
    Report::all().filter(is_missing).map(|report| Finding {
        stream: None,
        about: format!("{}, {}", report.app.label(), report.name),
        text: "Defined in the mission database, but never seen in this session.".into(),
        saving: 0.0,
    })
}
