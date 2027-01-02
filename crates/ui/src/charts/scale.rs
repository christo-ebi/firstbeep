//! Which values and times a chart shows, and where the grid lines go.

use firstbeep_core::ground::History;
use firstbeep_core::mission::Param;

use crate::state::ChartLine;

/// The visible part of the time axis, and how it maps to pixels.
#[derive(Clone, Copy, PartialEq, Default)]
pub struct TimeScale {
    pub t0: f64,
    pub t1: f64,
    /// Width of the data area, without the right margin.
    pub plot_width: f64,
    pub width: f64,
    pub height: f64,
    /// Seconds averaged into one point.
    pub bucket: f64,
    /// Text size in pixels.
    pub em: f64,
}

impl TimeScale {
    pub fn span(&self) -> f64 {
        self.t1 - self.t0
    }

    pub fn x(&self, t: f64) -> f64 {
        (t - self.t0) / self.span() * self.plot_width
    }

    pub fn time_at(&self, x: f64) -> f64 {
        self.t0 + x * self.seconds_per_pixel()
    }

    pub fn seconds_per_pixel(&self) -> f64 {
        self.span() / self.plot_width.max(1.0)
    }

    pub fn contains(&self, t: f64) -> bool {
        t > self.t0 && t < self.t1
    }

    pub fn clamp(&self, t: f64) -> f64 {
        t.clamp(self.t0, self.t1.max(self.t0))
    }
}

/// Lowest and highest value on a chart.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Range {
    pub low: f64,
    pub high: f64,
}

impl Range {
    pub fn size(self) -> f64 {
        self.high - self.low
    }

    pub fn contains(self, value: f64) -> bool {
        value > self.low && value < self.high
    }

    pub fn joined(self, other: Range) -> Range {
        Range { low: self.low.min(other.low), high: self.high.max(other.high) }
    }

    /// Moves part of the way towards another range.
    pub fn towards(self, to: Range, part: f64) -> Range {
        Range { low: self.low + (to.low - self.low) * part, high: self.high + (to.high - self.high) * part }
    }

    pub fn is_close_to(self, other: Range) -> bool {
        (self.low - other.low).abs() + (self.high - other.high).abs() < other.size() * 0.004
    }
}

/// What the height of a chart is for.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Fit {
    /// The line, and the limits that are near.
    WithLimits,
    /// The line in a sensible size.
    Plain,
    /// The line as large as possible.
    Line,
}

/// Range to show for a parameter: its true lows and highs, a sensible smallest
/// size, and any limit close enough to matter.
pub fn value_range(history: &History, param: Param, (t0, t1): (f64, f64), fit: Fit) -> Range {
    if !param.is_number() {
        return Range { low: -0.35, high: param.states.len() as f64 - 0.65 };
    }
    let values = || history.between(param, t0, t1).iter().filter(|v| !v.is_nan()).map(|v| f64::from(*v));
    let mut low = values().reduce(f64::min).unwrap_or(param.usual - 1.0);
    let mut high = values().reduce(f64::max).unwrap_or(param.usual + 1.0);
    let step = 10f64.powi(-(param.decimals as i32));
    let usual = if fit == Fit::Line { 0.0 } else { param.swing * 3.0 + param.noise * 4.0 };
    let smallest = usual.max(step * 4.0);
    if high - low < smallest {
        let middle = (high + low) / 2.0;
        (low, high) = (middle - smallest / 2.0, middle + smallest / 2.0);
    }
    if fit == Fit::WithLimits {
        let reach = (high - low) * 0.6;
        let (from, to) = (low - reach, high + reach);
        for limit in param.limits.into_iter().filter(|l| *l > from && *l < to) {
            (low, high) = (low.min(limit), high.max(limit));
        }
    }
    let margin = (high - low) * 0.1;
    Range { low: low - margin * 1.6, high: high + margin }
}

/// Whether each line needs a scale of its own, because their units differ.
pub fn has_own_scales(lines: &[ChartLine]) -> bool {
    let Some((first, rest)) = lines.split_first() else { return false };
    let unit = |line: &ChartLine| (line.param.eng, line.param.states.len());
    !rest.is_empty() && (first.param.eng.is_empty() || rest.iter().any(|line| unit(line) != unit(first)))
}

/// Seconds between two lines of the time grid.
pub fn time_step(span: f64, most_lines: f64) -> f64 {
    const STEPS: [f64; 13] = [1.0, 2.0, 5.0, 10.0, 15.0, 30.0, 60.0, 120.0, 300.0, 600.0, 900.0, 1800.0, 3600.0];
    STEPS.into_iter().find(|step| span / step <= most_lines).unwrap_or(7200.0)
}

/// A round distance between two lines of the value grid.
pub fn value_step(size: f64, lines: f64) -> f64 {
    let rough = size / lines;
    let magnitude = 10f64.powf(rough.log10().floor());
    let factor = match rough / magnitude {
        n if n < 1.5 => 1.0,
        n if n < 3.5 => 2.0,
        n if n < 7.5 => 5.0,
        _ => 10.0,
    };
    magnitude * factor
}

/// Values of the grid lines with their labels.
pub fn value_ticks(param: Param, range: Range, lines: f64) -> Vec<(f64, String)> {
    if !param.is_number() {
        return param.states.iter().enumerate().map(|(i, s)| (i as f64, s.to_string())).collect();
    }
    let step = value_step(range.size(), lines);
    let decimals = (-(step.log10().floor()) as i32).clamp(0, 4) as usize;
    let first = (range.low / step).ceil();
    let count = ((range.high / step).ceil() - first).clamp(0.0, 50.0) as u32;
    let value = |i: u32| (first + f64::from(i)) * step + 0.0; // no "-0"
    (0..count).map(|i| (value(i), format!("{:.decimals$}", value(i)).replace('-', "−"))).collect()
}

#[cfg(test)]
mod tests {
    use firstbeep_core::mission::demo::params::{BAT_TEMP, BUS_I, BUS_V, HEATER, OBC_T, TX};

    use super::*;
    use crate::state::ChartLine;

    #[test]
    fn grid_lines_are_round_and_inside() {
        let ticks = value_ticks(BUS_V, Range { low: -0.3, high: 1.05 }, 6.0);
        let labels: Vec<&str> = ticks.iter().map(|t| t.1.as_str()).collect();
        assert_eq!(labels, ["−0.2", "0.0", "0.2", "0.4", "0.6", "0.8", "1.0"]);
        assert_eq!(value_ticks(HEATER, Range { low: 0.0, high: 1.0 }, 6.0).len(), 2);
    }

    #[test]
    fn lines_share_a_scale_only_with_the_same_unit() {
        let own = |params: &[Param]| {
            has_own_scales(&params.iter().map(|p| ChartLine { param: *p, colour: 0 }).collect::<Vec<_>>())
        };
        assert!(!own(&[BAT_TEMP, OBC_T]) && !own(&[BUS_I]) && !own(&[]));
        assert!(own(&[BUS_V, BUS_I]) && own(&[HEATER, TX]));
    }
}
