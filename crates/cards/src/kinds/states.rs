use firstbeep_core::format;
use firstbeep_core::ground::{Ground, History};
use firstbeep_core::mission::{Card, Param, Size};

use crate::course::{Window, time_marks};
use crate::drawing::{Drawing, Place, Style, Tone, rect};
use crate::face::{Body, Face, Lane};

/// For how long something was in one state. None where nothing arrived.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Stretch {
    pub from: f64,
    pub to: f64,
    pub state: Option<usize>,
}

/// What state something was in, from the beginning of a window to its end.
pub fn stretches(history: &History, param: Param, window: Window) -> Vec<Stretch> {
    let (start, values) = window.values(history, param);
    let pause = history.usual_pause(param);
    let mut all: Vec<Stretch> = vec![];
    let mut heard: Option<(f64, usize)> = None;
    for (i, value) in values.iter().enumerate() {
        let t = start + i as f64;
        if !value.is_nan() {
            // A negative number is no state at all, and not the first one.
            let state = if value.round() < 0.0 { usize::MAX } else { value.round() as usize };
            heard = Some((t, state));
        }
        let state = heard.filter(|(at, _)| t - at <= pause).map(|(_, state)| state);
        match all.last_mut() {
            Some(last) if last.state == state => last.to = t + 1.0,
            _ => all.push(Stretch { from: t, to: t + 1.0, state }),
        }
    }
    all
}

/// The state that something is usually in, which is drawn quietly.
fn usual(param: Param) -> usize {
    let is_off = |state: &&str| ["OFF", "NO", "CLOSED", "IDLE", "NOMINAL"].contains(&state.to_uppercase().as_str());
    param.states.iter().position(is_off).unwrap_or(0)
}

/// What something was, as a strip. `letter` is how much of the width a letter needs.
pub fn strip(history: &History, param: Param, window: Window, letter: f64) -> Lane {
    let mut drawing = Drawing::default();
    let (mut quiet, mut strong, mut unknown) = (String::new(), String::new(), String::new());
    for stretch in stretches(history, param, window) {
        let (x, end) = (window.x(stretch.from).max(0.0), window.x(stretch.to).min(100.0));
        let path = match stretch.state {
            None => &mut unknown,
            Some(state) if state == usual(param) => &mut quiet,
            Some(_) => &mut strong,
        };
        rect(path, x, 6.0, (end - x - 0.25).max(0.25), 88.0);
        let name = stretch.state.map(|state| param.number(state as f64)).unwrap_or_default();
        if (name.chars().count() as f64 + 1.0) * letter < end - x {
            drawing.label(Place::Start, x + letter / 2.0, 50.0, name);
        }
    }
    drawing.add(Tone::Grid, Style::Fill, quiet);
    drawing.add(Tone::Ok, Style::Fill, strong);
    drawing.add(Tone::Stale, Style::Shade, unknown);
    Lane { name: param.name.into(), drawing }
}

pub fn states(ground: &Ground, card: &Card) -> Face {
    let window = Window::last(&ground.history, card.minutes);
    let letter = match card.size {
        Size::S => 4.2,
        Size::M => 1.7,
        Size::L => 1.0,
    };
    let lane = |param: &Param| strip(&ground.history, *param, window, letter);
    let mut lanes: Vec<Lane> = card.params.iter().map(lane).collect();
    if let Some(last) = lanes.last_mut() {
        last.drawing.times(window.from, window.to, time_marks(card.size));
    }
    Face {
        title: "Modes and switches".into(),
        sub: format::span(f64::from(card.minutes) * 60.0),
        body: Body::Lanes(lanes),
        ..Face::default()
    }
}
