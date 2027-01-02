use firstbeep_core::format;
use firstbeep_core::ground::Ground;
use firstbeep_core::mission::{Card, Health, Origin, Param, Subsystem};

use crate::course::{Window, time_marks};
use crate::drawing::{Drawing, Style, Tone, rect};
use crate::face::{Body, Face, Lane};

/// The worst that a parameter was in each box of time. None where nothing arrived.
fn worst(values: &[f32], param: Param, size: usize, boxes: &mut [Option<Health>], skipped: usize) {
    for (i, value) in values.iter().enumerate().filter(|(_, v)| !v.is_nan()) {
        if let Some(own) = boxes.get_mut((skipped + i) / size) {
            *own = (*own).max(Some(param.health_of(f64::from(*value))));
        }
    }
}

/// One box for each piece of time and subsystem.
pub fn health(ground: &Ground, card: &Card) -> Face {
    const BOXES: usize = 60;
    let window = Window::last(&ground.history, card.minutes);
    let size = usize::from(card.minutes).max(1);
    let lane = |subsystem: Subsystem| {
        let mut boxes = vec![None; BOXES];
        for param in subsystem.params() {
            let (start, values) = window.values(&ground.history, param);
            worst(values, param, size, &mut boxes, (start - window.from).max(0.0) as usize);
        }
        let mut drawing = Drawing::default();
        let width = 100.0 / BOXES as f64;
        for state in [None, Some(Health::Nominal), Some(Health::Warning), Some(Health::Alarm)] {
            let mut path = String::new();
            for (i, _) in boxes.iter().enumerate().filter(|(_, own)| **own == state) {
                rect(&mut path, i as f64 * width, 8.0, width - 0.25, 84.0);
            }
            drawing.add(state.map_or(Tone::Grid, Tone::of), Style::Fill, path);
        }
        Lane { name: subsystem.name.into(), drawing }
    };
    let mut lanes: Vec<Lane> = Subsystem::all().filter(|s| s.origin != Origin::Absent).map(lane).collect();
    if let Some(last) = lanes.last_mut() {
        last.drawing.times(window.from, window.to, time_marks(card.size));
    }
    Face {
        title: "Health history".into(),
        sub: format!("one box is {}", format::span(size as f64)),
        body: Body::Lanes(lanes),
        names: vec![
            (Tone::Ok, "Nominal".into()),
            (Tone::Warning, "Warning".into()),
            (Tone::Alarm, "Alarm".into()),
            (Tone::Grid, "No data".into()),
        ],
        ..Face::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use firstbeep_core::mission::demo::params::BUS_V;

    #[test]
    fn a_box_shows_the_worst_moment() {
        let mut boxes = vec![None; 3];
        let mut values = [28.0f32; 20];
        values[3] = 23.0;
        values[4] = 10.0;
        values[10..].fill(f32::NAN);
        worst(&values, BUS_V, 10, &mut boxes, 5);
        assert_eq!(boxes, [Some(Health::Alarm), Some(Health::Nominal), None]);
    }
}
