//! Packets as they arrive.

use std::collections::BTreeMap;

use firstbeep_core::format;
use firstbeep_core::ground::{Ground, PacketTotals};
use firstbeep_core::mission::{App, Card, Origin, Report};
use firstbeep_core::proto::Direction;

use crate::course::{Window, room, time_marks};
use crate::drawing::{Drawing, Style, Tone, rect, upright};
use crate::face::{Body, Face, Lane};
use crate::numbers::spread;

/// Received, damaged and missing packets of all apps, one bar for each piece of time.
pub fn packets(ground: &Ground, card: &Card) -> Face {
    let window = Window::last(&ground.history, card.minutes);
    let count = (room(card.size) / 2).min(usize::from(card.minutes) * 6).max(1);
    let size = (f64::from(card.minutes) * 60.0 / count as f64).ceil();
    let bar = |i: usize| {
        let from = window.from + i as f64 * size;
        App::all().fold(PacketTotals::default(), |sum, app| sum.plus(ground.history.packets(app, from, size as usize)))
    };
    let bars: Vec<PacketTotals> = (0..count).map(bar).collect();
    let most = bars.iter().map(|b| b.received + b.damaged + b.lost).max().unwrap_or(0).max(1);
    let width = 100.0 / count as f64;
    let mut paths = [String::new(), String::new(), String::new()];
    for (i, bar) in bars.iter().enumerate() {
        let mut top = 100.0;
        for (path, part) in paths.iter_mut().zip([bar.received, bar.damaged, bar.lost]) {
            // One among hundreds must still be seen.
            let height = if part == 0 { 0.0 } else { (f64::from(part) / f64::from(most) * 88.0).max(3.0) };
            rect(path, i as f64 * width + 0.2, top - height, width - 0.4, height);
            top -= height;
        }
    }
    let mut drawing = Drawing::default();
    for (path, tone) in paths.into_iter().zip([Tone::Ok, Tone::Damaged, Tone::Alarm]) {
        drawing.add(tone, Style::Fill, path);
    }
    drawing.times(window.from, window.to, time_marks(card.size));
    let total = bars.iter().fold(PacketTotals::default(), |sum, bar| sum.plus(*bar));
    Face {
        title: "Packets".into(),
        sub: format!("last {}", format::span(f64::from(card.minutes) * 60.0)),
        body: Body::Plot(drawing),
        names: vec![
            (Tone::Ok, format!("Received {}", total.received)),
            (Tone::Damaged, format!("Damaged {}", total.damaged)),
            (Tone::Alarm, format!("Missing {}", total.lost)),
        ],
        ..Face::default()
    }
}

/// One mark for each packet of the last seconds.
pub fn rhythm(ground: &Ground) -> Face {
    const SECONDS: f64 = 20.0;
    const APPS: usize = 6;
    let to = ground.history.last_t();
    let window = Window { from: to - SECONDS, to };
    let mut arrivals: BTreeMap<App, Vec<f64>> = BTreeMap::new();
    for packet in ground.packets.iter().rev().take_while(|packet| packet.t >= window.from) {
        if let Some(app) = packet.app.filter(|_| packet.direction == Direction::Telemetry && packet.t <= to) {
            arrivals.entry(app).or_default().push(packet.t);
        }
    }
    let apps: Vec<App> = App::all().filter(|app| app.subsystem.origin != Origin::Absent).take(APPS).collect();
    let (mut uneven, mut silent) = (vec![], vec![]);
    let mut lanes = vec![];
    for app in apps {
        let times = arrivals.remove(&app).unwrap_or_default();
        let marks: String = times.iter().map(|t| upright(window.x(*t), 15.0, 85.0)).collect();
        // Several reports in one second are one beat.
        let mut beats: Vec<f64> = times.iter().map(|t| t.floor()).collect();
        beats.dedup();
        let pauses: Vec<f64> = beats.iter().zip(beats.iter().skip(1)).map(|(a, b)| a - b).collect();
        // Something should have come by now, if it still comes as usual.
        let is_due = |report: Report| (1..=(SECONDS / 2.5) as u32).contains(&ground.report_periods[report]);
        let has_regular = Report::all().any(|report| report.app == app && is_due(report));
        let quiet_for = times.first().map_or(SECONDS, |newest| to - newest);
        let slowest = pauses.iter().copied().fold(1.0, f64::max);
        if has_regular && (times.is_empty() || quiet_for > slowest * 2.5 + 1.0) {
            silent.push(app.label());
        } else if spread(&pauses).is_some_and(|(_, noise)| noise > 0.3) {
            uneven.push(app.label());
        }
        let mut drawing = Drawing::default();
        drawing.add(if times.is_empty() { Tone::Stale } else { Tone::Ok }, Style::Bar, marks);
        lanes.push(Lane { name: app.label(), drawing });
    }
    if let Some(last) = lanes.last_mut() {
        last.drawing.times(window.from, window.to, 2);
    }
    let named = |apps: Vec<String>, what: &str| (!apps.is_empty()).then(|| format!("{what}: {}", apps.join(", ")));
    let mut foot: Vec<String> = [named(silent, "Silent"), named(uneven, "Uneven")].into_iter().flatten().collect();
    if foot.is_empty() {
        foot.push("All come regularly".into());
    }
    Face {
        title: "Packet rhythm".into(),
        sub: format!("last {SECONDS:.0} s"),
        body: Body::Lanes(lanes),
        foot,
        ..Face::default()
    }
}
