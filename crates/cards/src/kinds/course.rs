use firstbeep_core::ground::{Ground, SentCommand};
use firstbeep_core::mission::{Card, Health, Param, Size};

use crate::course::{Course, Window, least_range, room, time_marks};
use crate::drawing::{Drawing, Place, Range, Style, Tone, dot, level, upright};
use crate::face::{Body, Face, health_chip};
use crate::words::change_text;

/// Commands to the subsystem of a parameter that were sent in a window.
fn commands_in(ground: &Ground, param: Param, window: Window) -> impl Iterator<Item = &SentCommand> {
    let is_ours = move |c: &&SentCommand| c.app.subsystem == param.app.subsystem && c.left_the_ground();
    ground.commands.iter().filter(is_ours).filter(move |c| window.has(c.t))
}

/// Limits that are in sight.
pub(super) fn limit_lines(drawing: &mut Drawing, param: Param, range: Range) {
    let tones = [Tone::Alarm, Tone::Warning, Tone::Warning, Tone::Alarm];
    for (limit, tone) in param.limits.iter().zip(tones).filter(|(limit, _)| range.has(**limit)) {
        drawing.add(tone, Style::Dashed, level(range.y(*limit)));
    }
}

/// One value over time, with the commands to its subsystem.
pub fn trend(ground: &Ground, card: &Card, param: Param) -> Face {
    /// More marks than this would cover the line.
    const MARKS: usize = 4;
    let window = Window::last(&ground.history, card.minutes);
    let (_, values) = window.values(&ground.history, param);
    let value = ground.history.latest(param);
    let face = Face {
        chip: health_chip(ground.health.of(param)),
        note: change_text(param, values, value, card.minutes),
        ..Face::of(param, value)
    };
    let course = Course::of(&ground.history, param, window, room(card.size));
    let went = course.pieces.iter().flat_map(|piece| [piece.low, piece.high]).chain([value]);
    let range = Range::around(went, least_range(param)).filter(|_| !course.pieces.is_empty());
    let Some(range) = range else { return face.nothing("Nothing received yet") };
    let y = |v: f64| range.y(v);
    let tone = Tone::of(ground.health.of(param));
    let mut drawing = Drawing::default();
    drawing.heights(range, &range.ticks(if card.size == Size::S { 2 } else { 3 }), |v| param.number(v));
    drawing.add(tone, Style::Shade, course.area(y));
    // A peak that the average hides is still seen.
    drawing.add(tone, Style::Shade, course.band(y));
    limit_lines(&mut drawing, param, range);
    if let Some(first) = course.pieces.first() {
        drawing.add(
            Tone::Quiet,
            Style::Dotted,
            level(y(values.iter().copied().find(|v| !v.is_nan()).unwrap_or(first.mean))),
        );
    }
    let sent: Vec<&SentCommand> = commands_in(ground, param, window).collect();
    // Names that would cover each other are left out, the newest stays.
    let apart = match card.size {
        Size::S => 24.0,
        Size::M => 11.0,
        Size::L => 7.0,
    };
    let mut last = f64::INFINITY;
    for command in sent.iter().rev().take(MARKS) {
        let x = window.x(command.t);
        drawing.add(Tone::Quiet, Style::Thin, upright(x, 8.0, 100.0));
        if last - x > apart {
            drawing.label(Place::Tag, x, 4.0, format!("TC {}", command.count));
            last = x;
        }
    }
    drawing.add(tone, Style::Line, course.line(y));
    if value.is_finite() {
        let mut path = String::new();
        dot(&mut path, 100.0, y(value));
        drawing.add(tone, Style::BigDot, path);
    }
    drawing.times(window.from, window.to, time_marks(card.size));
    Face { body: Body::Plot(drawing), ..face }
}

/// Lowest, average and highest value of each minute, or of a few.
pub fn ranges(ground: &Ground, card: &Card, param: Param) -> Face {
    let window = Window::last(&ground.history, card.minutes);
    let value = ground.history.latest(param);
    let face = Face { chip: health_chip(ground.health.of(param)), ..Face::of(param, value) };
    let count = (room(card.size) / 2).min(usize::from(card.minutes)).max(1);
    let course = Course::of(&ground.history, param, window, count);
    let Some(range) = course.range(least_range(param)) else { return face.nothing("Nothing received yet") };
    let y = |v: f64| range.y(v);
    let mut drawing = Drawing::default();
    drawing.heights(range, &range.ticks(3), |v| param.number(v));
    limit_lines(&mut drawing, param, range);
    for health in [Health::Nominal, Health::Warning, Health::Alarm] {
        let worst = |low, high| param.health_of(low).max(param.health_of(high));
        let (mut bars, mut means) = (String::new(), String::new());
        for piece in course.pieces.iter().filter(|piece| worst(piece.low, piece.high) == health) {
            let x = piece.at * 100.0;
            bars += &upright(x, y(piece.low), y(piece.high));
            dot(&mut means, x, y(piece.mean));
        }
        drawing.add(Tone::of(health), Style::Bar, bars);
        drawing.add(Tone::Ink, Style::Dots, means);
    }
    drawing.times(window.from, window.to, time_marks(card.size));
    let each = (f64::from(card.minutes) * 60.0 / count as f64).ceil();
    let note = format!("each {}", firstbeep_core::format::span(each));
    Face { note, body: Body::Plot(drawing), ..face }
}
