use firstbeep_core::ground::Ground;
use firstbeep_core::mission::{Card, Health, Param, Size};

use crate::course::Window;
use crate::drawing::{Drawing, Place, Range, Style, Tone, rect, upright};
use crate::face::{Body, Face, health_chip};

/// How a parameter's range is cut by its limits, from low to high.
fn zones(param: Param, range: Range) -> Vec<(f64, f64, Health)> {
    let mut edges: Vec<f64> = param.limits.iter().copied().filter(|limit| range.has(*limit)).collect();
    edges.insert(0, range.low);
    edges.push(range.high);
    let pairs = edges.iter().zip(edges.iter().skip(1)).filter(|(a, b)| b > a);
    pairs.map(|(a, b)| (*a, *b, param.health_of(a + (b - a) / 2.0))).collect()
}

/// A range that shows all limits and the value.
fn range_of(param: Param, values: &[f64]) -> Option<Range> {
    let limits = param.limits.iter().copied().filter(|limit| !limit.is_nan());
    // With only a high limit, zero is the natural other end.
    let is_one_sided = param.limits.iter().take(2).all(|limit| limit.is_nan()) && values.iter().all(|v| *v >= 0.0);
    let zero = is_one_sided.then_some(0.0);
    let range = Range::around(limits.chain(values.iter().copied()).chain(zero), 0.0)?;
    Some(if is_one_sided { Range { low: 0.0, ..range } } else { range })
}

/// How far the nearest limit is, in words, or how far beyond one the value is already.
fn room(param: Param, value: f64) -> String {
    if !value.is_finite() {
        return String::new();
    }
    let [low_alarm, low_warning, high_warning, high_alarm] = param.limits;
    let beyond = |limit: f64, name: &str| format!("{} beyond the {name}", param.text((value - limit).abs()));
    if param.is_above(value, high_alarm) {
        return beyond(high_alarm, "high alarm");
    } else if param.is_below(value, low_alarm) {
        return beyond(low_alarm, "low alarm");
    } else if param.is_above(value, high_warning) {
        return beyond(high_warning, "high warning");
    } else if param.is_below(value, low_warning) {
        return beyond(low_warning, "low warning");
    }
    let distance = |limit: f64| (limit - value).abs();
    let named = [
        (low_warning, "low warning"),
        (high_warning, "high warning"),
        (low_alarm, "low alarm"),
        (high_alarm, "high alarm"),
    ];
    let set = named.into_iter().filter(|(limit, _)| !limit.is_nan());
    let nearest = set.min_by(|a, b| distance(a.0).total_cmp(&distance(b.0)));
    nearest.map_or_else(String::new, |(limit, name)| format!("{} to the {name}", param.text(distance(limit))))
}

/// Where a value is between its limits, and how far it went.
pub fn limits(ground: &Ground, card: &Card, param: Param) -> Face {
    let value = ground.history.latest(param);
    let went = Window::last(&ground.history, card.minutes).range(&ground.history, param);
    let face = Face { chip: health_chip(ground.health.of(param)), ..Face::of(param, value) };
    let known: Vec<f64> = went.into_iter().flat_map(|(low, high)| [low, high]).collect();
    let Some(range) = range_of(param, &known) else { return face.nothing("Nothing received yet") };
    let x = |v: f64| 100.0 - range.y(v);
    let mut drawing = Drawing::default();
    for (from, to, health) in zones(param, range) {
        let mut path = String::new();
        rect(&mut path, x(from) + 0.3, 45.0, x(to) - x(from) - 0.6, 18.0);
        drawing.add(Tone::of(health), Style::Fill, path);
    }
    if let Some((low, high)) = went {
        let mut path = String::new();
        rect(&mut path, x(low), 31.0, (x(high) - x(low)).max(0.8), 5.0);
        drawing.add(Tone::Quiet, Style::Fill, path);
    }
    if value.is_finite() {
        drawing.add(Tone::Ink, Style::Bar, upright(x(value), 32.0, 76.0));
    }
    // How much of the width a digit needs.
    let digit = match card.size {
        Size::S => 2.9,
        Size::M => 1.3,
        Size::L => 0.9,
    };
    let mut last = f64::NEG_INFINITY;
    for limit in param.limits.iter().filter(|limit| !limit.is_nan()) {
        let text = param.number(*limit);
        // Two numbers that would cover each other are one too many.
        if x(*limit) - last > (text.chars().count() as f64 + 1.0) * digit {
            drawing.label(Place::Below, x(*limit), 100.0, text);
            last = x(*limit);
        }
    }
    let went = went.map(|(low, high)| format!("{} to {}", param.number(low), param.text(high)));
    Face { body: Body::Plot(drawing), foot: vec![went.unwrap_or_default(), room(param, value)], ..face }
}

#[cfg(test)]
mod tests {
    use super::*;
    use firstbeep_core::mission::demo::params::{BUS_V, CPU};

    #[test]
    fn zones_follow_the_limits() {
        let of = |param| {
            let range = range_of(param, &[30.0]).unwrap();
            zones(param, range).into_iter().map(|(_, _, health)| health).collect::<Vec<_>>()
        };
        use Health::{Alarm, Nominal, Warning};
        assert_eq!(of(BUS_V), [Alarm, Warning, Nominal, Warning, Alarm]);
        // Without a low limit, it begins at zero.
        assert_eq!(of(CPU), [Nominal, Warning, Alarm]);
        assert_eq!(range_of(CPU, &[30.0]).unwrap().low, 0.0);
        assert_eq!(room(BUS_V, 27.0), "3.00 V to the low warning");
        assert_eq!(room(BUS_V, 23.0), "1.00 V beyond the low warning");
        assert_eq!(room(BUS_V, 40.0), "6.40 V beyond the high alarm");
        assert_eq!(room(BUS_V, f64::NAN), "");
    }
}
