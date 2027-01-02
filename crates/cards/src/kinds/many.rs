//! Several values in one drawing.

use firstbeep_core::format;
use firstbeep_core::ground::Ground;
use firstbeep_core::mission::{Card, Param};

use crate::course::{Course, Window, least_range, room, time_marks};
use crate::drawing::{Drawing, Place, Range, Style, Tone, level, rect};
use crate::face::{Body, Face, Lane};
use crate::numbers::quantiles;

/// Where a value is between its limits: 0 at the low one, 1 at the high.
fn between(param: Param, value: f64) -> f64 {
    let (low, high) = param.good_range();
    low.zip(high).map_or(f64::NAN, |(low, high)| (value - low) / (high - low))
}

/// Values of any unit in one chart, each between its own limits.
pub fn compare(ground: &Ground, card: &Card) -> Face {
    let window = Window::last(&ground.history, card.minutes);
    let courses: Vec<(Param, Course)> = card
        .params
        .iter()
        .map(|param| (*param, Course::of(&ground.history, *param, window, room(card.size))))
        .collect();
    let all = courses
        .iter()
        .flat_map(|(param, course)| course.pieces.iter().flat_map(|p| [p.low, p.high].map(|v| between(*param, v))));
    // Both limits are always in sight.
    let range = Range::around(all.chain([0.0, 1.0]), 1.2).unwrap_or(Range { low: 0.0, high: 1.0 });
    let mut drawing = Drawing::default();
    for (at, text) in [(0.0, "Low limit"), (1.0, "High limit")] {
        drawing.add(Tone::Warning, Style::Dashed, level(range.y(at)));
        drawing.label(Place::Right, 100.0, range.y(at), text);
    }
    drawing.add(Tone::Grid, Style::Thin, level(range.y(0.5)));
    for (i, (param, course)) in courses.iter().enumerate() {
        // A peak that the average hides is still seen.
        drawing.add(Tone::Line(i), Style::Shade, course.band(|v| range.y(between(*param, v))));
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
/// middle of what the value did in this time. The middle is the median, and the colour
/// is strongest where the outer twentieth begins, so that one peak does not pale the rest.
pub fn many(ground: &Ground, card: &Card) -> Face {
    /// So much further away than usual is a peak.
    const PEAK: f64 = 1.5;
    let window = Window::last(&ground.history, card.minutes);
    let lane = |param: &Param| {
        let course = Course::of(&ground.history, *param, window, room(card.size));
        let mut drawing = Drawing::default();
        let (_, values) = window.values(&ground.history, *param);
        let Some([low, middle, high]) = quantiles(values, [0.025, 0.5, 0.975]) else {
            return Lane { name: param.name.into(), drawing };
        };
        let half = (high - middle).max(middle - low).max(least_range(*param) / 2.0);
        let width = 100.0 / room(card.size) as f64;
        for (tone, sign) in [(Tone::Line(0), -1.0), (Tone::Line(1), 1.0)] {
            let (mut pale, mut strong) = (String::new(), String::new());
            for piece in &course.pieces {
                // The average, unless the piece has a peak that it hides.
                let peak = if sign < 0.0 { piece.low } else { piece.high };
                let usual = (piece.mean - middle) / half * sign;
                let most = (peak - middle) / half * sign;
                let away = if most > PEAK { most } else { usual } * 2.0;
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
