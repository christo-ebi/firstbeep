//! What can be shown below a chart, or beside it. Each is off until someone asks
//! for it.

use firstbeep_core::format;
use firstbeep_core::ground::{Ground, History};
use firstbeep_core::mission::{Health, Param};

use crate::course::{Course, Window, least_range};
use crate::drawing::{Drawing, Place, Style, Tone, level, rect};
use crate::face::Lane;
use crate::kinds::states;
use crate::numbers::{crossings, mean, spectrum};
use crate::words::signed;

/// Values that must be beyond a limit in a row, as for the real limits.
const HOLD: usize = 3;

/// All there is on record of a parameter, small, with the times at which it was out
/// of its limits.
pub fn overview(history: &History, param: Param) -> (Window, Drawing) {
    const PIECES: usize = 240;
    let window = Window { from: history.first_t(), to: history.last_t().max(history.first_t() + 60.0) };
    let course = Course::of(history, param, window, PIECES);
    let mut drawing = Drawing::default();
    let Some(range) = course.range(least_range(param)) else { return (window, drawing) };
    let width = 100.0 / PIECES as f64;
    let worst = |low, high| param.health_of(low).max(param.health_of(high));
    for health in [Health::Warning, Health::Alarm] {
        let mut path = String::new();
        for piece in course.pieces.iter().filter(|piece| worst(piece.low, piece.high) == health) {
            rect(&mut path, piece.at * 100.0 - width, 0.0, width * 2.0, 100.0);
        }
        drawing.add(Tone::of(health), Style::Shade, path);
    }
    drawing.add(Tone::Quiet, Style::Line, course.line(|v| 15.0 + range.y(v) * 0.7));
    (window, drawing)
}

/// Modes and switches, one strip each.
pub fn switches(history: &History, params: &[Param], window: Window) -> Vec<Lane> {
    const LETTER: f64 = 1.0;
    params.iter().map(|param| states::strip(history, *param, window, LETTER)).collect()
}

/// What a value did between two moments.
pub fn measured(history: &History, param: Param, a: f64, b: f64) -> Vec<(&'static str, String)> {
    let (from, to) = (a.min(b).round(), a.max(b).round());
    let values = history.between(param, from, to);
    let at = |t: f64| mean(history.between(param, t - 1.0, t + 1.0));
    let mut facts = vec![("A to B", format::span(to - from))];
    if let (Some(first), Some(last), true) = (at(from), at(to), param.is_number()) {
        let change = last - first;
        facts.push(("Change", signed(param, change)));
        if to > from {
            facts.push(("Per minute", signed(param, change / (to - from) * 60.0)));
        }
    }
    if let (Some((low, high)), Some(average), true) = (history.range(param, from, to), mean(values), param.is_number())
    {
        facts.push(("Low", param.text(low)));
        facts.push(("Average", param.text(average)));
        facts.push(("High", param.text(high)));
    }
    facts
}

/// How often a limit would have warned in all there is on record.
pub fn would_warn(history: &History, param: Param, limit: f64, is_high: bool) -> usize {
    let values = history.since(param, history.first_t());
    crossings(values, |v| if is_high { param.is_above(v, limit) } else { param.is_below(v, limit) }, HOLD)
}

/// The rhythms in a value, and the strongest in words, if one stands out.
pub fn frequencies(ground: &Ground, param: Param, from: f64, to: f64) -> Option<(Drawing, String)> {
    /// Longer would take too long to work out, and shows no faster rhythms.
    const MOST: f64 = 1024.0;
    const BARS: usize = 128;
    let values = ground.history.between(param, from.max(to - MOST + 1.0), to);
    let all = spectrum(values);
    if all.len() < 16 {
        return None;
    }
    let size = all.len().div_ceil(BARS);
    // The strongest of several is shown, so that no rhythm disappears.
    let bars: Vec<f64> = all.chunks(size).map(|chunk| chunk.iter().copied().fold(0.0, f64::max)).collect();
    let highest = bars.iter().copied().fold(0.0, f64::max).max(1e-12);
    let width = 100.0 / bars.len() as f64;
    let mut path = String::new();
    for (i, bar) in bars.iter().enumerate() {
        rect(&mut path, i as f64 * width + 0.08, 100.0 - bar / highest * 88.0, width - 0.16, bar / highest * 88.0);
    }
    let mut drawing = Drawing::default();
    drawing.add(Tone::Line(0), Style::Fill, path);
    drawing.add(Tone::Grid, Style::Thin, level(100.0));
    for period in [20.0, 10.0, 5.0, 4.0, 3.0, 2.5] {
        drawing.label(Place::Below, 200.0 / period, 100.0, format!("{period} s"));
    }
    Some((drawing, strongest(&all, values.len() as f64)))
}

/// The rhythm that stands out, if there is one. The slowest are rather a part of a
/// single movement.
fn strongest(all: &[f64], seconds: f64) -> String {
    const SLOWEST: usize = 4;
    let mut sorted = all.to_vec();
    sorted.sort_by(f64::total_cmp);
    let middle = sorted.get(sorted.len() / 2).copied().unwrap_or(0.0);
    let found = all.iter().enumerate().skip(SLOWEST).max_by(|a, b| a.1.total_cmp(b.1));
    match found.filter(|(_, strength)| **strength > middle * 6.0 && **strength > 0.0) {
        Some((at, _)) => {
            let period = seconds / (at as f64 + 1.0);
            let text = if period < 60.0 { format!("{period:.1} s") } else { format::span(period.round()) };
            format!("Strongest: every {text}")
        }
        None => "No rhythm stands out".into(),
    }
}

/// How much there is on record, in words.
pub fn reach(history: &History) -> String {
    let seconds = history.last_t() - history.first_t();
    format::span(if seconds < 60.0 { seconds } else { (seconds / 60.0).round() * 60.0 })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_rhythm_has_to_stand_out() {
        let mut all = vec![1.0; 100];
        assert_eq!(strongest(&all, 200.0), "No rhythm stands out");
        all[24] = 9.0;
        assert_eq!(strongest(&all, 200.0), "Strongest: every 8.0 s");
        assert_eq!(strongest(&vec![0.0; 100], 200.0), "No rhythm stands out");
    }
}
