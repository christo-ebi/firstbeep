use firstbeep_core::format;
use firstbeep_core::ground::Ground;
use firstbeep_core::mission::{Card, Param};

use crate::course::{Course, Window, least_range};
use crate::drawing::Tone;
use crate::face::{Body, Face, Row, health_chip};
use crate::numbers::{mean, spread};
use crate::words::{arrow, change, change_text, signed};

/// A subsystem and one of its values.
pub fn value(ground: &Ground, card: &Card, param: Param) -> Face {
    let window = Window::last(&ground.history, card.minutes);
    let (_, values) = window.values(&ground.history, param);
    let subsystem = param.app.subsystem;
    let tone = Tone::of(ground.health.of(param));
    let row = Row {
        name: param.name.into(),
        value: param.text(ground.history.latest(param)),
        note: change_text(param, values, ground.history.latest(param), card.minutes),
        spark: Course::of(&ground.history, param, window, 60).spark(tone, least_range(param)),
        opens: Some(param),
        ..Row::default()
    };
    Face {
        title: subsystem.name.into(),
        sub: format!("{} · {}", subsystem.key, subsystem.origin.label()),
        chip: health_chip(ground.subsystem_health(subsystem)),
        body: Body::Rows(vec![row]),
        opens: Some(param),
        ..Face::default()
    }
}

/// Several values, one below the other.
pub fn watch(ground: &Ground, card: &Card) -> Face {
    let window = Window::last(&ground.history, card.minutes);
    let row = |param: &Param| {
        let (_, values) = window.values(&ground.history, *param);
        let change = change(values, ground.history.latest(*param)).filter(|_| param.is_number());
        let tone = Tone::of(ground.health.of(*param));
        Row {
            name: param.name.into(),
            sub: param.app.subsystem.key.into(),
            spark: Course::of(&ground.history, *param, window, 60).spark(tone, least_range(*param)),
            value: param.text(ground.history.latest(*param)),
            note: change.map(|change| signed(*param, change)).unwrap_or_default(),
            tone,
            opens: Some(*param),
            ..Row::default()
        }
    };
    Face {
        title: "Watch list".into(),
        sub: format::span(f64::from(card.minutes) * 60.0),
        body: Body::Rows(card.params.iter().map(row).collect()),
        ..Face::default()
    }
}

/// Less than so many times the usual change is noise. One step of a counter is not.
const WORTH_SAYING: f64 = 4.0;

/// How many times more than usual a value has changed.
fn surprise(param: Param, values: &[f64]) -> Option<f64> {
    const ENDS: usize = 10;
    let begin = spread(values.get(..ENDS)?)?;
    let end = mean(values.get(values.len().checked_sub(ENDS)?..)?)?;
    let noise = begin.1.max(param.noise + param.swing).max(10f64.powi(-(param.decimals as i32)) / WORTH_SAYING);
    Some((end - begin.0).abs() / noise)
}

/// What has changed most, measured against how much each value usually changes.
pub fn movers(ground: &Ground, card: &Card) -> Face {
    let window = Window::last(&ground.history, card.minutes);
    let mut moved: Vec<(f64, Param, f64)> = vec![];
    for param in Param::all().filter(|param| param.is_number()) {
        let (_, values) = window.values(&ground.history, param);
        if let (Some(surprise), Some(change)) = (surprise(param, values), change(values, ground.history.latest(param)))
            && surprise >= WORTH_SAYING
        {
            moved.push((surprise, param, change));
        }
    }
    moved.sort_by(|a, b| b.0.total_cmp(&a.0));
    let row = |(_, param, change): (f64, Param, f64)| Row {
        name: param.name.into(),
        sub: param.app.subsystem.key.into(),
        value: signed(param, change),
        note: arrow(param, change).into(),
        tone: Tone::of(ground.health.of(param)),
        opens: Some(param),
        ..Row::default()
    };
    let rows: Vec<Row> = moved.into_iter().take(super::rows(card)).map(row).collect();
    let span = format::span(f64::from(card.minutes) * 60.0);
    let face = Face { title: "Biggest changes".into(), sub: format!("last {span}"), ..Face::default() };
    match rows.is_empty() {
        true => face.nothing("Nothing has changed more than usual"),
        false => Face { body: Body::Rows(rows), ..face },
    }
}
