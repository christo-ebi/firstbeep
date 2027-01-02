use firstbeep_core::format;
use firstbeep_core::ground::Ground;
use firstbeep_core::mission::{Card, Param};

use crate::course::{Course, Window, least_range, room};
use crate::drawing::{Drawing, Place, Range, Style, Tone};
use crate::face::{Body, Face};

/// The last orbits on top of each other. An orbit is as long as the card says, and
/// the right edge is now for all of them.
pub fn orbit(ground: &Ground, card: &Card, param: Param) -> Face {
    const ORBITS: usize = 4;
    let length = f64::from(card.minutes) * 60.0;
    let end = Window::last(&ground.history, card.minutes).to;
    let began = end - length + 1.0;
    let courses: Vec<Course> = (0..ORBITS)
        .map(|i| began - i as f64 * length)
        .filter(|from| from + length > ground.history.first_t())
        .map(|from| Window { from, to: from + length - 1.0 })
        .map(|window| Course::of(&ground.history, param, window, room(card.size)))
        .filter(|course| !course.pieces.is_empty())
        .collect();
    let value = ground.history.latest(param);
    let face = Face { note: format!("orbit of {}", format::span(length)), ..Face::of(param, value) };
    let all = courses.iter().flat_map(|course| course.pieces.iter().map(|piece| piece.mean));
    let (Some(range), Some((now, before))) = (Range::around(all, least_range(param)), courses.split_first()) else {
        return face.nothing("Nothing received yet");
    };
    let mut drawing = Drawing::default();
    drawing.heights(range, &range.ticks(2), |v| param.number(v));
    let quiet: String = before.iter().map(|course| course.line(|v| range.y(v))).collect();
    drawing.add(Tone::Quiet, Style::Line, quiet);
    drawing.add(Tone::Line(0), Style::Line, now.line(|v| range.y(v)));
    for part in [0.75, 0.5, 0.25] {
        let back = length * part;
        let text = if length < 600.0 { format!("−{back:.0} s") } else { format!("−{:.0} min", back / 60.0) };
        drawing.label(Place::Below, (1.0 - part) * 100.0, 100.0, text);
    }
    let mut names = vec![(Tone::Line(0), "Last orbit".to_string())];
    if !before.is_empty() {
        names.push((Tone::Quiet, format!("{} before", before.len())));
    }
    Face { body: Body::Plot(drawing), names, ..face }
}
