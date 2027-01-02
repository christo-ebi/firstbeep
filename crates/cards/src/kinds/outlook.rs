use firstbeep_core::format;
use firstbeep_core::ground::Ground;
use firstbeep_core::mission::{Card, Param};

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
/// more than its own noise. Further than the time looked at, nothing is foretold.
fn arrival(param: Param, line: Trend, seconds: f64) -> Option<Arrival> {
    if (line.slope * seconds).abs() < 3.0 * line.noise.max(10f64.powi(-(param.decimals as i32))) {
        return None;
    }
    let ahead = param.limits.iter().copied().filter(|limit| !limit.is_nan());
    let when = ahead.map(|limit| Arrival { limit, seconds: (limit - line.end) / line.slope });
    let next = when.filter(|arrival| arrival.seconds > 0.0).min_by(|a, b| a.seconds.total_cmp(&b.seconds))?;
    (next.seconds <= seconds).then_some(next)
}

/// Goes on with the line of the last quarter of the time.
pub fn outlook(ground: &Ground, card: &Card, param: Param) -> Face {
    /// Part of the drawing that is already past.
    const PAST: f64 = 0.7;
    let window = Window::last(&ground.history, card.minutes);
    let value = ground.history.latest(param);
    let face = Face { chip: health_chip(ground.health.of(param)), ..Face::of(param, value) };
    let seconds = f64::from(card.minutes) * 60.0;
    let recent = Window { from: window.to - seconds / 4.0, ..window };
    let course = Course::of(&ground.history, param, window, room(card.size));
    let line = trend(recent.values(&ground.history, param).1).filter(|_| !value.is_nan());
    let (Some(line), Some(own)) = (line, course.range(least_range(param))) else {
        return face.nothing("Not enough values yet");
    };
    let arrival = arrival(param, line, seconds / 4.0);
    let ahead = seconds * (1.0 - PAST) / PAST;
    let end = line.end + line.slope * ahead;
    let sure = line.noise * 2.0;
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
        let fan = format!("M{now} {:.1}L100 {:.1}L100 {:.1}Z", y(line.end), y(end + sure), y(end - sure));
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
        None => "No limit ahead".into(),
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
        let falling = Trend { end: 26.0, slope: -0.01, noise: 0.02 };
        let found = arrival(BUS_V, falling, 900.0).unwrap();
        assert_eq!((found.limit, found.seconds.round()), (24.0, 200.0));
        // Noise, a direction without a limit near enough, and one away from all limits.
        assert_eq!(arrival(BUS_V, Trend { noise: 9.0, ..falling }, 900.0), None);
        assert_eq!(arrival(BUS_V, falling, 100.0), None);
        assert_eq!(arrival(BUS_V, Trend { end: 99.0, slope: 1.0, noise: 0.0 }, 900.0), None);
        assert_eq!((about(20.0), about(200.0)), ("1 min".into(), "3 min".into()));
    }
}
