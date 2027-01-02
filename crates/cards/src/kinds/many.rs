//! Several values in one drawing.

use firstbeep_core::format;
use firstbeep_core::ground::Ground;
use firstbeep_core::mission::{Card, Param};

use crate::course::{Course, Window, least_range, room, time_marks};
use crate::drawing::{Drawing, Place, Range, Style, Tone, level, rect};
use crate::face::{Body, Face, Lane};

/// Where a value is between its warning limits: 0 at the low one, 1 at the high.
fn between(param: Param, value: f64) -> f64 {
    let [_, low, high, _] = param.limits;
    (value - low) / (high - low)
}

/// Values of any unit in one chart, each between its own limits.
pub fn compare(ground: &Ground, card: &Card) -> Face {
    let window = Window::last(&ground.history, card.minutes);
    let courses: Vec<(Param, Course)> = card
        .params
        .iter()
        .map(|param| (*param, Course::of(&ground.history, *param, window, room(card.size))))
        .collect();
    let all = courses.iter().flat_map(|(param, course)| course.pieces.iter().map(|p| between(*param, p.mean)));
    // Both limits are always in sight.
    let range = Range::around(all.chain([0.0, 1.0]), 1.2).unwrap_or(Range { low: 0.0, high: 1.0 });
    let mut drawing = Drawing::default();
    for (at, text) in [(0.0, "Low limit"), (1.0, "High limit")] {
        drawing.add(Tone::Warning, Style::Dashed, level(range.y(at)));
        drawing.label(Place::Right, 100.0, range.y(at), text);
    }
    drawing.add(Tone::Grid, Style::Thin, level(range.y(0.5)));
    for (i, (param, course)) in courses.iter().enumerate() {
        drawing.add(Tone::Line(i), Style::Line, course.line(|v| range.y(between(*param, v))));
    }
    drawing.times(window.from, window.to, time_marks(card.size));
    let name = |(i, param): (usize, &Param)| {
        let value = ground.history.latest(*param);
        (Tone::Line(i), format!("{} {}", param.name, param.text(value)))
    };
    Face {
        title: "Between their limits".into(),
        sub: format::span(f64::from(card.minutes) * 60.0),
        body: Body::Plot(drawing),
        names: card.params.iter().enumerate().map(name).collect(),
        ..Face::default()
    }
}

/// Many values in little space: the stronger the colour, the further from the
/// middle of what the value did in this time.
pub fn many(ground: &Ground, card: &Card) -> Face {
    let window = Window::last(&ground.history, card.minutes);
    let lane = |param: &Param| {
        let course = Course::of(&ground.history, *param, window, room(card.size));
        let mut drawing = Drawing::default();
        let Some(range) = course.range(least_range(*param)) else {
            return Lane { name: param.name.into(), drawing };
        };
        let half = (range.high - range.low) / 2.0;
        let width = 100.0 / room(card.size) as f64;
        for (tone, sign) in [(Tone::Line(0), -1.0), (Tone::Line(1), 1.0)] {
            let (mut pale, mut strong) = (String::new(), String::new());
            for piece in &course.pieces {
                let away = (piece.mean - range.low - half) / half * sign * 2.0;
                let x = piece.at * 100.0 - width / 2.0;
                let (low, high) = (away.clamp(0.0, 1.0) * 100.0, (away - 1.0).clamp(0.0, 1.0) * 100.0);
                rect(&mut pale, x, 100.0 - low, width + 0.05, low);
                rect(&mut strong, x, 100.0 - high, width + 0.05, high);
            }
            drawing.add(tone, Style::Shade, pale);
            drawing.add(tone, Style::Fill, strong);
        }
        Lane { name: param.name.into(), drawing }
    };
    let mut lanes: Vec<Lane> = card.params.iter().map(lane).collect();
    if let Some(last) = lanes.last_mut() {
        last.drawing.times(window.from, window.to, time_marks(card.size));
    }
    Face {
        title: "Many values at once".into(),
        sub: format::span(f64::from(card.minutes) * 60.0),
        body: Body::Lanes(lanes),
        names: vec![(Tone::Line(0), "Below its middle".into()), (Tone::Line(1), "Above its middle".into())],
        ..Face::default()
    }
}
