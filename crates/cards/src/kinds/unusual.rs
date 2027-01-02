//! Values within their limits that are still not as they usually are. Hints, and
//! never alarms: what is usual is learned, so a fault that was there from the
//! beginning looks usual.

use firstbeep_core::format;
use firstbeep_core::ground::Ground;
use firstbeep_core::mission::{Card, Param};

use super::course::limit_lines;
use crate::course::{Course, Window, least_range, room, time_marks};
use crate::drawing::{Drawing, Range, Style, Tone, dot, rect};
use crate::face::{Body, Face};
use crate::numbers::{quantiles, smooth, spread};
use crate::words::signed;

/// The newest values are not learned from, or a fault would soon be usual.
const NEWEST: usize = 120;
/// Values that must be known before anything is called usual.
const ENOUGH: usize = 300;

/// A finer step than this is not shown anyway.
fn step(param: Param) -> f64 {
    10f64.powi(-(param.decimals as i32))
}

/// Where nearly all values were, apart from the newest.
fn usual_range(param: Param, values: &[f32]) -> Option<(f64, f64)> {
    let learned = values.get(..values.len().checked_sub(NEWEST)?)?;
    if learned.iter().filter(|v| !v.is_nan()).count() < ENOUGH {
        return None;
    }
    let [low, high] = quantiles(learned, [0.01, 0.99])?;
    let air = ((high - low) * 0.1).max(step(param));
    Some((low - air, high + air))
}

/// Several in a row, so that one odd value says nothing.
fn is_outside(values: &[f32], (low, high): (f64, f64)) -> bool {
    const IN_A_ROW: usize = 5;
    let mut last = values.iter().rev().filter(|v| !v.is_nan()).take(IN_A_ROW).map(|v| f64::from(*v)).peekable();
    last.peek().is_some() && last.all(|v| v < low || v > high)
}

pub fn usual(ground: &Ground, card: &Card, param: Param) -> Face {
    let window = Window::last(&ground.history, card.minutes);
    let (_, values) = window.values(&ground.history, param);
    let value = ground.history.latest(param);
    let face = Face::of(param, value);
    let course = Course::of(&ground.history, param, window, room(card.size));
    let (Some(own), Some((low, high))) = (course.range(least_range(param)), usual_range(param, values)) else {
        return face.nothing("Still learning what is usual. This takes about 7 minutes");
    };
    let Some(range) = Range::around([own.low, own.high, low, high].into_iter(), 0.0) else { return face };
    let y = |v: f64| range.y(v);
    let mut drawing = Drawing::default();
    drawing.heights(range, &range.ticks(2), |v| param.number(v));
    let mut band = String::new();
    rect(&mut band, 0.0, y(high), 100.0, y(low) - y(high));
    drawing.add(Tone::Quiet, Style::Shade, band);
    limit_lines(&mut drawing, param, range);
    let tone = Tone::of(ground.health.of(param));
    drawing.add(tone, Style::Line, course.line(y));
    if let Some(last) = course.pieces.last() {
        let mut path = String::new();
        dot(&mut path, last.at * 100.0, y(last.mean));
        drawing.add(tone, Style::BigDot, path);
    }
    drawing.times(window.from, window.to, time_marks(card.size));
    let word = if is_outside(values, (low, high)) { "Unusual" } else { "As usual" };
    Face {
        chip: Some((Tone::Ink, word.into())),
        note: format!("usual: {} to {}", param.number(low), param.number(high)),
        body: Body::Plot(drawing),
        ..face
    }
}

/// How far the smoothed line may go, from where it began. None if there is too
/// little to say.
fn start_band(param: Param, means: &[f64], weight: f64) -> Option<(f64, f64)> {
    let begin: Vec<f32> = means.get(..means.len() / 5)?.iter().map(|v| *v as f32).collect();
    let (middle, noise) = spread(&begin).filter(|_| begin.len() >= 8)?;
    // Three times the noise that is left after smoothing, as in control charts.
    let room = (3.0 * noise * (weight / (2.0 - weight)).sqrt()).max(step(param) * 0.5);
    Some((middle - room, middle + room))
}

/// Small, slow changes that noise hides.
pub fn drift(ground: &Ground, card: &Card, param: Param) -> Face {
    const WEIGHT: f64 = 0.1;
    let window = Window::last(&ground.history, card.minutes).known(&ground.history);
    let value = ground.history.latest(param);
    let face = Face::of(param, value);
    // Always fine enough to have a beginning to compare with.
    let course = Course::of(&ground.history, param, window, room(card.size).max(120));
    let means: Vec<f64> = course.pieces.iter().map(|piece| piece.mean).collect();
    let line = smooth(means.iter().copied(), WEIGHT);
    let (Some((low, high)), Some(end)) = (start_band(param, &means, WEIGHT), line.last().copied()) else {
        return face.nothing("Not enough values yet");
    };
    let Some(range) = Range::around(means.iter().copied().chain([low, high]), 0.0) else { return face };
    let y = |v: f64| range.y(v);
    let mut drawing = Drawing::default();
    drawing.heights(range, &range.ticks(2), |v| format!("{v:.*}", param.decimals.max(1)));
    let mut band = String::new();
    rect(&mut band, 0.0, y(high), 100.0, y(low) - y(high));
    drawing.add(Tone::Quiet, Style::Shade, band);
    let (mut dots, mut smoothed) = (String::new(), course.clone());
    course.pieces.iter().for_each(|piece| dot(&mut dots, piece.at * 100.0, y(piece.mean)));
    smoothed.pieces.iter_mut().zip(&line).for_each(|(piece, v)| piece.mean = *v);
    drawing.add(Tone::Quiet, Style::Dots, dots);
    drawing.add(Tone::Line(0), Style::Line, smoothed.line(y));
    drawing.times(window.from, window.to, time_marks(card.size));
    let has_left = end < low || end > high;
    let since = window.from + course.pieces.first().map_or(0.0, |piece| piece.at) * (window.to - window.from);
    let change = signed(param, end - (low + high) / 2.0);
    Face {
        chip: Some((Tone::Ink, if has_left { "Drifting" } else { "Steady" }.into())),
        note: format!("{change} since {}", format::hhmm(since)),
        body: Body::Plot(drawing),
        names: vec![(Tone::Line(0), "Smoothed".into()), (Tone::Quiet, "Where it began".into())],
        ..face
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use firstbeep_core::mission::demo::params::V3V3;

    /// Always the same, and close enough to noise.
    fn noise(i: usize) -> f64 {
        ((i * 7919) % 101) as f64 / 50.0 - 1.0
    }

    #[test]
    fn a_new_level_is_unusual_and_one_odd_value_is_not() {
        let mut values: Vec<f32> = (0..1000).map(|i| (3.3 + 0.01 * noise(i)) as f32).collect();
        let band = usual_range(V3V3, &values).unwrap();
        assert!(!is_outside(&values, band));
        values[999] = 3.5;
        assert!(!is_outside(&values, band));
        values[990..].fill(3.4);
        assert!(is_outside(&values, usual_range(V3V3, &values).unwrap()));
        assert_eq!(usual_range(V3V3, &values[..400]), None);
        assert!(!is_outside(&[], band));
    }

    #[test]
    fn a_drift_smaller_than_the_noise_is_found() {
        let steady: Vec<f64> = (0..240).map(|i| 3.3 + 0.01 * noise(i)).collect();
        let drifting: Vec<f64> = steady.iter().enumerate().map(|(i, v)| v - 0.00006 * i as f64).collect();
        let has_left = |means: &[f64]| {
            let (low, high) = start_band(V3V3, means, 0.1).unwrap();
            let end = *smooth(means.iter().copied(), 0.1).last().unwrap();
            end < low || end > high
        };
        assert!(!has_left(&steady) && has_left(&drifting));
    }
}
