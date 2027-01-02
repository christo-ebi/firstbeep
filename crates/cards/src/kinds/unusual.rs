//! Values within their limits that are still not as they usually are. Hints, and
//! never alarms: what is usual is learned, so a fault that was there from the
//! beginning looks usual.

use firstbeep_core::format;
use firstbeep_core::ground::Ground;
use firstbeep_core::mission::{Card, Health, Param};

use super::course::limit_lines;
use crate::course::{Course, Window, least_range, room, time_marks};
use crate::drawing::{Drawing, Range, Style, Tone, dot, rect};
use crate::face::{Body, Face, health_chip};
use crate::numbers::{quantiles, smooth};
use crate::words::signed;

/// Values that must be known before anything is called usual.
const ENOUGH: usize = 300;
/// Values that are judged together.
const MINUTE: usize = 60;
/// How much further than all before, as a part of their range, a minute may go and
/// still be a part of the same movement.
const GROWTH: f64 = 0.25;

/// A finer step than this is not shown anyway.
fn step(param: Param) -> f64 {
    10f64.powi(-(param.decimals as i32))
}

/// Where nearly all values were, and whether the value has been elsewhere for the last
/// minute or longer.
struct Usual {
    low: f64,
    high: f64,
    has_left: bool,
}

/// Learns minute by minute. One that is far from all before it is set aside, and counts
/// only once the value has come back from there. So a new level that stays is never
/// learned, however long it lasts, but a heater that goes on and off is.
fn usual_range(param: Param, values: &[f64]) -> Option<Usual> {
    let minutes: Vec<&[f64]> = values.chunks(MINUTE).collect();
    let mut learned: Vec<f64> = Vec::with_capacity(values.len());
    let mut aside: Vec<&[f64]> = vec![];
    let (mut low, mut high) = (f64::INFINITY, f64::NEG_INFINITY);
    for minute in minutes {
        // Without its outermost values, so that one odd value does not decide.
        let Some([least, most]) = quantiles(minute, [0.05, 0.95]) else { continue };
        let room = ((high - low) * GROWTH).max(step(param));
        let is_new = learned.len() >= ENOUGH && (least < low - room || most > high + room);
        if is_new {
            aside.push(minute);
            continue;
        }
        for known in aside.drain(..).chain([minute]) {
            let [least, most] = quantiles(known, [0.05, 0.95]).unwrap_or([low, high]);
            (low, high) = (low.min(least), high.max(most));
            learned.extend(known.iter().filter(|v| !v.is_nan()));
        }
    }
    if learned.len() < ENOUGH {
        return None;
    }
    let [low, high] = quantiles(&learned, [0.01, 0.99])?;
    let air = ((high - low) * 0.1).max(step(param));
    let known_aside = aside.iter().flat_map(|minute| minute.iter()).filter(|v| !v.is_nan()).count();
    Some(Usual { low: low - air, high: high + air, has_left: known_aside >= MINUTE / 2 })
}

/// Several in a row, so that one odd value says nothing.
fn is_outside(values: &[f64], low: f64, high: f64) -> bool {
    const IN_A_ROW: usize = 5;
    let mut last = values.iter().rev().filter(|v| !v.is_nan()).take(IN_A_ROW).copied().peekable();
    last.peek().is_some() && last.all(|v| v < low || v > high)
}

/// What is hinted at, unless nothing arrives: then nothing is known.
fn hint(value: f64, word: &str) -> Option<(Tone, String)> {
    if value.is_nan() { health_chip(Health::Stale) } else { Some((Tone::Ink, word.into())) }
}

pub fn usual(ground: &Ground, card: &Card, param: Param) -> Face {
    let window = Window::last(&ground.history, card.minutes);
    let (_, values) = window.values(&ground.history, param);
    let value = ground.history.latest(param);
    let face = Face::of(param, value);
    let course = Course::of(&ground.history, param, window, room(card.size));
    let (Some(own), Some(Usual { low, high, has_left })) =
        (course.range(least_range(param)), usual_range(param, values))
    else {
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
    let word = if has_left || is_outside(values, low, high) { "Unusual" } else { "As usual" };
    Face {
        chip: hint(value, word),
        note: format!("usual: {} to {}", param.number(low), param.number(high)),
        body: Body::Plot(drawing),
        ..face
    }
}

/// How far the smoothed line may go, from where it began. None if there is too
/// little to say.
fn start_band(param: Param, means: &[f64], weight: f64) -> Option<(f64, f64)> {
    let begin = means.get(..means.len() / 5).filter(|begin| begin.len() >= 8)?;
    // The median, and the usual distance from it: a minute of warming up at the very
    // beginning must not make the band wider. 1.48 makes it a standard deviation.
    let [middle] = quantiles(begin, [0.5])?;
    let away: Vec<f64> = begin.iter().map(|v| (v - middle).abs()).collect();
    let noise = quantiles(&away, [0.5])?[0] * 1.4826;
    // Values that follow each other closely say less than independent ones.
    let pairs = begin.iter().zip(begin.iter().skip(1));
    let (own, next) =
        pairs.fold((0.0, 0.0), |(own, next), (a, b)| (own + (a - middle).powi(2), next + (a - middle) * (b - middle)));
    let alike = (next / f64::max(own, 1e-300)).clamp(0.0, 0.9);
    let few = (1.0 + alike) / (1.0 - alike);
    // What is left of the noise after smoothing, and what is not known about the middle.
    // Three and a half times that, as control charts do for short beginnings.
    let unsure = (few * (weight / (2.0 - weight) + 1.57 / begin.len() as f64)).sqrt();
    let room = (3.5 * noise * unsure).max(step(param) * 0.5);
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
        chip: hint(value, if has_left { "Drifting" } else { "Steady" }),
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

    fn word(values: &[f64]) -> Option<&'static str> {
        let Usual { low, high, has_left } = usual_range(V3V3, values)?;
        Some(if has_left || is_outside(values, low, high) { "Unusual" } else { "As usual" })
    }

    #[test]
    fn a_new_level_stays_unusual_and_one_odd_value_is_not() {
        let steady = |n: usize| -> Vec<f64> { (0..n).map(|i| 3.3 + 0.01 * noise(i)).collect() };
        let mut values = steady(3600);
        assert_eq!((word(&values), word(&values[..200])), (Some("As usual"), None));
        values[3599] = 3.5;
        assert_eq!(word(&values), Some("As usual"));
        // Ten seconds, a few minutes, and half an hour after it changed.
        for since in [10, 90, 130, 300, 1800] {
            let mut values = steady(3600);
            values[3600 - since..].iter_mut().for_each(|v| *v += 0.05);
            assert_eq!(word(&values), Some("Unusual"), "{since}");
            // The same with ten times the noise.
            let mut values = steady(3600);
            values[3600 - since..].iter_mut().for_each(|v| *v = 3.3 + (*v - 3.3) * 10.0);
            assert!(since < 60 || word(&values) == Some("Unusual"), "{since}");
        }
    }

    #[test]
    fn what_goes_to_and_fro_is_usual() {
        let switching: Vec<f64> =
            (0..3600).map(|i| if i / 400 % 3 == 1 { 2.2 } else { 1.3 } + 0.01 * noise(i)).collect();
        let orbit: Vec<f64> =
            (0..3600).map(|i| 20.0 + 9.0 * (i as f64 / 5400.0 * std::f64::consts::TAU).sin()).collect();
        for end in [1300, 1700, 2900, 3600] {
            assert_eq!((word(&orbit[..end]), end), (Some("As usual"), end));
        }
        assert_eq!((word(&switching[..1000]), word(&switching)), (Some("As usual"), Some("As usual")));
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
