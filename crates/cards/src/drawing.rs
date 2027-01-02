//! Drawings in percent: 0, 0 is the top left corner, 100, 100 the bottom right.
//! They fit any size without being worked out again.

use std::fmt::Write;

use firstbeep_core::format;
use firstbeep_core::mission::Health;

/// What a colour means. Green never means "more": it means within limits.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Tone {
    Ok,
    Warning,
    Alarm,
    /// Nothing is known.
    Stale,
    Damaged,
    /// Lines that are told apart only by their colour. There are six.
    Line(usize),
    #[default]
    Ink,
    /// In the background: earlier times, usual ranges.
    Quiet,
    Grid,
}

impl Tone {
    pub fn of(health: Health) -> Tone {
        match health {
            Health::Nominal => Tone::Ok,
            Health::Stale => Tone::Stale,
            Health::Warning => Tone::Warning,
            Health::Alarm => Tone::Alarm,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Style {
    Line,
    Thin,
    Dashed,
    Dotted,
    /// A dot at the end of each piece.
    Dots,
    BigDot,
    Fill,
    /// See-through.
    Shade,
    /// A short thick line, for ranges.
    Bar,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Shape {
    /// As in the `d` of an SVG path.
    pub path: String,
    pub tone: Tone,
    pub style: Style,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Place {
    /// In the margin on the right, at a height.
    Right,
    /// In the margin below.
    Below,
    /// In the drawing, in a small frame.
    Tag,
    /// In the drawing, beginning at the point.
    Start,
    /// In the drawing, ending at the point.
    End,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Label {
    pub x: f64,
    pub y: f64,
    pub text: String,
    pub place: Place,
}

#[derive(Clone, PartialEq, Debug, Default)]
pub struct Drawing {
    pub shapes: Vec<Shape>,
    pub labels: Vec<Label>,
}

impl Drawing {
    pub fn add(&mut self, tone: Tone, style: Style, path: String) {
        if !path.is_empty() {
            self.shapes.push(Shape { path, tone, style });
        }
    }

    pub fn label(&mut self, place: Place, x: f64, y: f64, text: impl Into<String>) {
        self.labels.push(Label { x: round(x), y: round(y), text: text.into(), place });
    }

    /// Times along the foot, evenly spaced.
    pub fn times(&mut self, from: f64, to: f64, count: usize) {
        for i in 0..count {
            let part = (i as f64 + 0.5) / count as f64;
            let t = from + (to - from) * part;
            let text = if to - from < 300.0 { format::clock(t) } else { format::hhmm(t) };
            self.label(Place::Below, part * 100.0, 100.0, text);
        }
    }

    /// Heights with a line and a number.
    pub fn heights(&mut self, range: Range, ticks: &[f64], text: impl Fn(f64) -> String) {
        for tick in ticks {
            let y = range.y(*tick);
            self.add(Tone::Grid, Style::Thin, level(y));
            self.label(Place::Right, 100.0, y, text(*tick));
        }
    }
}

/// One digit after the point is finer than any screen.
fn round(v: f64) -> f64 {
    (v * 10.0).round() / 10.0
}

pub fn level(y: f64) -> String {
    format!("M0 {y:.1}H100")
}

pub fn upright(x: f64, from: f64, to: f64) -> String {
    format!("M{x:.1} {from:.1}V{to:.1}")
}

/// A dot is a line without length and with a round end.
pub fn dot(path: &mut String, x: f64, y: f64) {
    let _ = write!(path, "M{x:.1} {y:.1}h0");
}

pub fn rect(path: &mut String, x: f64, y: f64, width: f64, height: f64) {
    if width > 0.0 && height > 0.0 {
        let _ = write!(path, "M{x:.2} {y:.1}h{width:.2}v{height:.1}h-{width:.2}z");
    }
}

/// The values from the foot to the top of a drawing.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Range {
    pub low: f64,
    pub high: f64,
}

impl Range {
    /// Around values, with some air, and never smaller than `least`.
    pub fn around(values: impl Iterator<Item = f64>, least: f64) -> Option<Range> {
        let known = values.filter(|v| v.is_finite());
        let (low, high) = known.fold((f64::INFINITY, f64::NEG_INFINITY), |(l, h), v| (l.min(v), h.max(v)));
        if low > high {
            return None;
        }
        let half = ((high - low) * 0.56).max(least / 2.0).max(high.abs().max(1e-9) * 1e-6);
        let middle = low + (high - low) / 2.0;
        Some(Range { low: middle - half, high: middle + half })
    }

    pub fn y(self, value: f64) -> f64 {
        100.0 * (1.0 - (value - self.low) / (self.high - self.low))
    }

    pub fn has(self, value: f64) -> bool {
        value >= self.low && value <= self.high
    }

    /// Round numbers inside, about as many as asked for. At least two, because one alone
    /// says nothing about heights.
    pub fn ticks(self, count: usize) -> Vec<f64> {
        let ticks = (count..count + 4).map(|count| self.round_numbers(count));
        ticks.reduce(|found, finer| if found.len() < 2 { finer } else { found }).unwrap_or_default()
    }

    fn round_numbers(self, count: usize) -> Vec<f64> {
        let rough = (self.high - self.low) / count.max(1) as f64;
        let size = 10f64.powf(rough.log10().floor());
        let step = [1.0, 2.0, 5.0, 10.0].into_iter().map(|n| n * size).find(|s| *s >= rough * 0.7).unwrap_or(rough);
        if !step.is_normal() {
            return vec![];
        }
        let first = (self.low / step).ceil();
        (0..=count * 2).map(|i| (first + i as f64) * step).take_while(|v| *v <= self.high).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_range_has_air_and_round_numbers() {
        let range = Range::around([24.0, f64::NAN, 28.0].into_iter(), 0.0).unwrap();
        assert!(range.low < 24.0 && range.high > 28.0 && range.y(28.0) > 0.0 && range.y(24.0) < 100.0);
        assert_eq!(range.ticks(2), [24.0, 26.0, 28.0]);
        assert_eq!(Range::around([f64::NAN].into_iter(), 1.0), None);
        // A value that never changes still gets a place in the middle.
        for flat in [0.0, 5.0, -3e9] {
            let range = Range::around([flat].into_iter(), 0.0).unwrap();
            assert!((range.y(flat) - 50.0).abs() < 1.0 && range.ticks(3).len() < 8, "{flat}");
        }
    }
}
