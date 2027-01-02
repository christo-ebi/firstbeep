use firstbeep_core::format;
use firstbeep_core::ground::Ground;
use firstbeep_core::mission::{Card, Param};

use crate::course::{Course, Window, least_range, room};
use crate::drawing::{Drawing, Place, Style, Tone, dot, level, upright};
use crate::face::{Body, Face};

fn axis(param: Param) -> String {
    if param.eng.is_empty() { param.name.into() } else { format!("{}, {}", param.name, param.eng) }
}

/// Two values against each other. Newer points are stronger.
pub fn pair(ground: &Ground, card: &Card) -> Face {
    let face = Face {
        title: "One against another".into(),
        sub: format::span(f64::from(card.minutes) * 60.0),
        ..Face::default()
    };
    let [across, up] = card.params.as_slice() else { return face.nothing("Choose two parameters") };
    let window = Window::last(&ground.history, card.minutes);
    let course = |param: Param| Course::of(&ground.history, param, window, room(card.size) * 2);
    let (a, b) = (course(*across), course(*up));
    let (Some(ra), Some(rb)) = (a.range(least_range(*across)), b.range(least_range(*up))) else {
        return face.nothing("Nothing received yet");
    };
    // Both are cut into the same pieces of time.
    let mut others = b.pieces.iter().peekable();
    let mut points: Vec<(f64, f64, f64)> = vec![];
    for piece in &a.pieces {
        while others.next_if(|other| other.at < piece.at - 1e-6).is_some() {}
        if let Some(other) = others.peek().filter(|other| (other.at - piece.at).abs() < 1e-3) {
            points.push((piece.at, 100.0 - ra.y(piece.mean), rb.y(other.mean)));
        }
    }
    let mut drawing = Drawing::default();
    drawing.add(Tone::Grid, Style::Thin, level(100.0) + &upright(0.0, 0.0, 100.0));
    let (mut older, mut newer, mut now) = (String::new(), String::new(), String::new());
    for (at, x, y) in &points {
        dot(if *at < 0.75 { &mut older } else { &mut newer }, *x, *y);
    }
    let latest = |param: Param| ground.history.latest(param);
    let (x, y) = (100.0 - ra.y(latest(*across)), rb.y(latest(*up)));
    if x.is_finite() && y.is_finite() {
        dot(&mut now, x.clamp(0.0, 100.0), y.clamp(0.0, 100.0));
    }
    drawing.add(Tone::Quiet, Style::Dots, older);
    drawing.add(Tone::Line(0), Style::Dots, newer);
    drawing.add(Tone::Line(0), Style::BigDot, now);
    for tick in ra.ticks(3) {
        drawing.label(Place::Below, 100.0 - ra.y(tick), 100.0, across.number(tick));
    }
    for tick in rb.ticks(2) {
        drawing.label(Place::Right, 100.0, rb.y(tick), up.number(tick));
    }
    let foot = vec![format!("Up: {}", axis(*up)), format!("Across: {}", axis(*across))];
    Face { body: Body::Plot(drawing), foot, ..face }
}
