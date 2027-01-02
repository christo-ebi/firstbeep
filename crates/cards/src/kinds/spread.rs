use firstbeep_core::ground::Ground;
use firstbeep_core::mission::{Card, Param, Size};

use crate::course::{Window, least_range};
use crate::drawing::{Drawing, Place, Range, Style, Tone, level, rect};
use crate::face::{Body, Face, health_chip};
use crate::numbers::{histogram, quantiles};

/// How often each value occurred.
pub fn spread(ground: &Ground, card: &Card, param: Param) -> Face {
    let window = Window::last(&ground.history, card.minutes);
    // With the lowest and highest of each second, where several values came.
    let (_, seconds) = window.values(&ground.history, param);
    let within = ground.history.within_seconds(param, window.from, window.to);
    let values: Vec<f64> = seconds.iter().copied().chain(within.flat_map(|(low, high)| [low, high])).collect();
    let value = ground.history.latest(param);
    let face = Face { chip: health_chip(ground.health.of(param)), ..Face::of(param, value) };
    let Some((low, high)) = window.range(&ground.history, param) else { return face.nothing("Nothing received yet") };
    let Some(range) = Range::around([low, high].into_iter(), least_range(param)) else { return face };
    let count = if card.size == Size::S { 14 } else { 28 };
    let bins = histogram(&values, range.low, range.high, count);
    let most = bins.iter().copied().max().unwrap_or(1).max(1) as f64;
    let width = 100.0 / count as f64;
    let middle = |i: usize| range.low + (range.high - range.low) * (i as f64 + 0.5) / count as f64;
    let is_now = |i: usize| (100.0 - range.y(value) - i as f64 * width).clamp(0.0, width) % width > 0.0;
    let mut drawing = Drawing::default();
    for (i, bin) in bins.iter().enumerate().filter(|(_, bin)| **bin > 0) {
        // A single value must not disappear.
        let height = (*bin as f64 / most * 96.0).max(2.0);
        let mut path = String::new();
        rect(&mut path, i as f64 * width + 0.3, 100.0 - height, width - 0.6, height);
        let tone = Tone::of(param.health_of(middle(i)));
        drawing.add(tone, if is_now(i) { Style::Fill } else { Style::Shade }, path);
    }
    drawing.add(Tone::Grid, Style::Thin, level(100.0));
    for tick in range.ticks(3) {
        drawing.label(Place::Below, 100.0 - range.y(tick), 100.0, param.number(tick));
    }
    let usual = quantiles(&values, [0.025, 0.975])
        .map(|[low, high]| format!("95 % of the time {} to {}", param.number(low), param.text(high)));
    Face { body: Body::Plot(drawing), foot: usual.into_iter().collect(), ..face }
}
