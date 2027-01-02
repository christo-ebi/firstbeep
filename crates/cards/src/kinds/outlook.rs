use firstbeep_core::format;
use firstbeep_core::ground::Ground;
use firstbeep_core::mission::{Card, Health, Param};

use super::course::limit_lines;
use crate::course::{Course, Window, least_range, room};
use crate::drawing::{Drawing, Place, Range, Style, Tone, dot, level};
use crate::face::{Body, Face, health_chip};
use crate::numbers::{Trend, trend};

/// The next limit in the direction in which a value goes, and when it gets there.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Arrival {
    limit: f64,
    seconds: f64,
}

/// None for a value that stays where it is: its line has to rise or fall clearly
/// more than its own noise can explain. Further than `seconds`, nothing is foretold.
fn arrival(param: Param, line: Trend, value: f64, seconds: f64) -> Option<Arrival> {
    let least = (line.doubt() * 3.0).max(10f64.powi(-(param.decimals as i32)));
    if (line.slope * line.seconds).abs() < least {
        return None;
    }
    // Only limits that lie ahead of the value itself. One that it has passed is no news.
    let ahead = param.limits.iter().copied().filter(|limit| (limit - value) * line.slope > 0.0);
    let when = ahead.map(|limit| Arrival { limit, seconds: ((limit - line.end) / line.slope).max(0.0) });
    when.min_by(|a, b| a.seconds.total_cmp(&b.seconds)).filter(|next| next.seconds <= seconds)
}

/// The line that goes on: over the last quarter of the time, or less if the value has
/// changed its direction since, or has jumped.
fn recent_line(values: &[f64]) -> Option<Trend> {
    const SHORTEST: usize = 60;
    const PARTS: usize = 32;
    /// Two lines must explain so much more than one, or the bend is only noise.
    const CLEARLY: f64 = 0.3;
    let whole = trend(values)?;
    let misfit = |line: Trend, count: usize| line.noise.powi(2) * count as f64;
    let split = |part: usize| {
        let (older, newer) = values.split_at_checked(values.len() * part / PARTS)?;
        let both = misfit(trend(older)?, older.len()) + misfit(trend(newer)?, newer.len());
        (newer.len() >= SHORTEST).then_some((both, newer))
    };
    let best = (1..PARTS).filter_map(split).min_by(|a, b| a.0.total_cmp(&b.0));
    match best.filter(|(both, _)| *both < misfit(whole, values.len()) * CLEARLY) {
        // It may have changed more than once.
        Some((_, newer)) => recent_line(newer),
        None => Some(whole),
    }
}

/// Goes on with the line of the last minutes.
pub fn outlook(ground: &Ground, card: &Card, param: Param) -> Face {
    /// Part of the drawing that is already past.
    const PAST: f64 = 0.7;
    let window = Window::last(&ground.history, card.minutes);
    let value = ground.history.latest(param);
    let face = Face { chip: health_chip(ground.health.of(param)), ..Face::of(param, value) };
    let seconds = f64::from(card.minutes) * 60.0;
    let recent = Window { from: window.to - seconds / 4.0, ..window };
    let course = Course::of(&ground.history, param, window, room(card.size));
    let line = recent_line(recent.values(&ground.history, param).1).filter(|_| value.is_finite());
    let (Some(line), Some(own)) = (line, course.range(least_range(param))) else {
        return face.nothing("Not enough values yet");
    };
    // As far as the drawing reaches.
    let ahead = seconds * (1.0 - PAST) / PAST;
    let arrival = arrival(param, line, value, ahead);
    let end = line.end + line.slope * ahead;
    // Nineteen of twenty times within.
    let (near, sure) = (line.doubt_at(0.0) * 2.0, line.doubt_at(ahead) * 2.0);
    let foretold = arrival.into_iter().flat_map(|arrival| [arrival.limit, end - sure, end + sure]);
    let Some(range) = Range::around([own.low, own.high].into_iter().chain(foretold), 0.0) else { return face };
    let y = |v: f64| range.y(v);
    let now = PAST * 100.0;
    let mut drawing = Drawing::default();
    drawing.heights(range, &range.ticks(2), |v| param.number(v));
    limit_lines(&mut drawing, param, range);
    let mut past = course.clone();
    past.pieces.iter_mut().for_each(|piece| piece.at *= PAST);
    drawing.add(Tone::of(ground.health.of(param)), Style::Line, past.line(y));
    if arrival.is_some() {
        // The further ahead, the less is known.
        let (top, foot) = (y(line.end + near), y(line.end - near));
        let fan = format!("M{now} {top:.1}L100 {:.1}L100 {:.1}L{now} {foot:.1}Z", y(end + sure), y(end - sure));
        drawing.add(Tone::Quiet, Style::Shade, fan);
        drawing.add(Tone::Ink, Style::Dashed, format!("M{now} {:.1}L100 {:.1}", y(line.end), y(end)));
        drawing.label(Place::Below, 90.0, 100.0, "Estimate");
    }
    let mut here = String::new();
    // Where the estimate begins, or else where the line ends.
    let last = course.pieces.last().map_or(line.end, |piece| piece.mean);
    dot(&mut here, now, y(if arrival.is_some() { line.end } else { last }));
    drawing.add(Tone::of(ground.health.of(param)), Style::BigDot, here);
    drawing.add(Tone::Grid, Style::Thin, level(100.0));
    drawing.label(Place::Below, now, 100.0, "Now");
    let note = match arrival {
        Some(arrival) => format!("{} in about {}", param.text(arrival.limit), about(arrival.seconds)),
        None if ground.health.of(param) == Health::Alarm => "Beyond its alarm limit".into(),
        None => format!("No limit within {}", about(ahead)),
    };
    Face { note, body: Body::Plot(drawing), ..face }
}

/// An estimate does not know seconds.
fn about(seconds: f64) -> String {
    if seconds < 60.0 { "1 min".into() } else { format::span((seconds / 60.0).round() * 60.0) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use firstbeep_core::mission::demo::params::BUS_V;

    #[test]
    fn only_a_clear_direction_is_an_outlook() {
        let falling = Trend { end: 26.0, slope: -0.01, noise: 0.02, seconds: 900.0, weight: 900.0 };
        let found = arrival(BUS_V, falling, 26.0, 900.0).unwrap();
        assert_eq!((found.limit, found.seconds.round()), (24.0, 200.0));
        // Noise, a direction without a limit near enough, and one away from all limits.
        assert_eq!(arrival(BUS_V, Trend { noise: 30.0, ..falling }, 26.0, 900.0), None);
        assert_eq!(arrival(BUS_V, falling, 26.0, 100.0), None);
        assert_eq!(arrival(BUS_V, Trend { end: 99.0, slope: 1.0, ..falling }, 99.0, 900.0), None);
        // Already below the warning: the alarm is next.
        assert_eq!(arrival(BUS_V, Trend { end: 23.0, ..falling }, 23.0, 900.0).unwrap().limit, 22.0);
        assert_eq!((about(20.0), about(200.0)), ("1 min".into(), "3 min".into()));
    }

    #[test]
    fn a_change_of_direction_is_noticed() {
        let noise = |i: usize| ((i * 7919) % 101) as f64 / 500.0 - 0.1;
        let bent = |turn: usize| -> Vec<f64> {
            (0..900).map(|i: usize| 20.0 + i.saturating_sub(turn) as f64 * 0.1 + noise(i)).collect()
        };
        for turn in [0, 420, 600, 750] {
            let line = recent_line(&bent(turn)).unwrap();
            assert!((line.slope - 0.1).abs() < 0.02, "{turn}: {line:?}");
        }
        // One step, and flat since then, leads nowhere.
        let step: Vec<f64> = (0..900).map(|i| if i < 500 { 20.0 } else { 60.0 } + noise(i)).collect();
        assert!(recent_line(&step).unwrap().slope.abs() < 0.002);
    }
}
