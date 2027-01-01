//! Bars at the foot of a chart: packets received, damaged and missing. The
//! last two can be clicked.

use firstbeep_core::ground::{Ground, History, PacketTotals};
use firstbeep_core::mission::App;

use super::plot::Plot;
use super::scale::TimeScale;
use crate::state::ChartLine;

/// The apps whose packets carry these lines.
pub fn apps_of(lines: impl Iterator<Item = ChartLine>) -> Vec<App> {
    let mut apps: Vec<App> = lines.map(|line| line.param.app).collect();
    apps.sort_unstable();
    apps.dedup();
    apps
}

fn totals(history: &History, apps: &[App], t: f64, seconds: f64) -> PacketTotals {
    let each = apps.iter().map(|app| history.packets(*app, t, seconds as usize));
    each.fold(PacketTotals::default(), PacketTotals::plus)
}

/// Where the bars are, in pixels.
struct Bars {
    /// Seconds per bar.
    seconds: f64,
    /// From one bar to the next.
    pitch: f64,
    width: f64,
    /// The line they stand on, and their full height.
    base: f64,
    height: f64,
}

impl Bars {
    fn of(time: &TimeScale) -> Bars {
        const STEPS: [f64; 7] = [1.0, 2.0, 5.0, 10.0, 20.0, 30.0, 60.0];
        let pitch = |seconds: f64| seconds / time.seconds_per_pixel();
        let seconds = STEPS.into_iter().find(|s| pitch(*s) >= 3.6).unwrap_or(120.0);
        Bars {
            seconds,
            pitch: pitch(seconds),
            width: (pitch(seconds) - 1.2).clamp(1.2, 9.0),
            base: (time.height - 2.25 * time.em).round(),
            height: 1.05 * time.em,
        }
    }

    /// Start of the bar that a time belongs to.
    fn start(&self, t: f64) -> f64 {
        (t / self.seconds).floor() * self.seconds
    }
}

impl Plot<'_> {
    /// Position tells the kinds apart as well as colour: received grow up,
    /// damaged sit on top, missing hang below the line.
    pub fn draw_packet_bars(&self, history: &History, apps: &[App]) {
        let (c, em) = (self.canvas, self.em());
        let bars = Bars::of(&self.time);
        let full = (bars.seconds * 1.35 * apps.len() as f64).max(1.0) + 1.0;
        let mut t = bars.start(self.time.t0);
        while t < self.time.t1 {
            let packets = totals(history, apps, t, bars.seconds);
            let x = self.x(t);
            let received = (f64::from(packets.received) / full).min(1.0) * bars.height;
            c.set_global_alpha(((x + bars.pitch) / (3.2 * em)).clamp(0.12, 1.0) * 0.62);
            c.set_fill_style_str(self.theme.received());
            c.fill_rect(x, bars.base - received, bars.width, received);
            c.set_global_alpha(1.0);
            let size = |count: u32, most: f64| (f64::from(count) / full * bars.height).clamp(0.4 * em, most * em);
            if packets.damaged > 0 {
                let height = size(packets.damaged, 0.7);
                let gap = if received > 0.0 { 1.0 } else { 0.0 };
                c.set_fill_style_str(&self.theme.damaged);
                c.fill_rect(x, bars.base - received - gap - height, bars.width, height);
            }
            if packets.lost > 0 {
                c.set_fill_style_str(&self.theme.alarm);
                c.fill_rect(x, bars.base + 1.5, bars.width, size(packets.lost, 0.6));
            }
            t += bars.seconds;
        }
        c.set_stroke_style_str(&self.theme.grid);
        c.set_line_width(1.0);
        self.stroke_line(0.0, bars.base + 0.5, self.time.width, bars.base + 0.5);
    }
}

/// A mark for damaged or missing packets, under the pointer.
#[derive(Clone, Copy, PartialEq)]
pub struct FlawMark {
    pub is_damage: bool,
    pub count: u32,
    /// Number of the packet or the gap to open.
    pub id: u32,
    pub t: f64,
}

impl FlawMark {
    pub fn text(&self) -> String {
        let kind = if self.is_damage { "damaged" } else { "missing" };
        let (noun, from) = if self.count == 1 { ("packet", "at") } else { ("packets", "from") };
        let time = firstbeep_core::format::clock(self.t);
        format!("{} {kind} {noun} {from} {time}. Click to inspect.", self.count)
    }
}

/// The mark nearest to a point. The marks are only a few pixels wide, so
/// `reach` pixels to either side count too.
pub fn flaw_at(ground: &Ground, apps: &[App], time: &TimeScale, (x, y): (f64, f64), reach: f64) -> Option<FlawMark> {
    if time.plot_width <= 0.0 || time.em <= 0.0 {
        return None;
    }
    let bars = Bars::of(time);
    if y < bars.base - bars.height - 1.1 * time.em || y > bars.base + 1.1 * time.em {
        return None;
    }
    let mut best: Option<(f64, FlawMark)> = None;
    let mut t = bars.start(time.time_at(x - reach - bars.width));
    let last = bars.start(time.time_at(x + reach));
    while t <= last {
        let left = time.x(t);
        let distance = (left - x).max(x - left - bars.width).max(0.0);
        let packets = totals(&ground.history, apps, t, bars.seconds);
        for (is_damage, count) in [(true, packets.damaged), (false, packets.lost)] {
            // Damaged marks are above the line and missing ones below it.
            let is_other_side = is_damage != (y <= bars.base);
            let score = distance + if is_other_side { reach } else { 0.0 };
            let is_better = best.as_ref().is_none_or(|(other, _)| score < *other);
            if count == 0 || distance > reach || !is_better {
                continue;
            }
            let end = t + bars.seconds;
            let found = if is_damage {
                ground.packets.damaged_between(apps, t, end)
            } else {
                ground.packets.missing_between(apps, t, end)
            };
            if let Some(flaw) = found {
                best = Some((score, FlawMark { is_damage, count, id: flaw.id, t: flaw.t }));
            }
        }
        t += bars.seconds;
    }
    best.map(|(_, mark)| mark)
}

/// Height at which the keyboard looks for marks.
pub fn bar_line(time: &TimeScale) -> f64 {
    Bars::of(time).base
}
