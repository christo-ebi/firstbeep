use firstbeep_core::format;
use firstbeep_core::ground::Ground;
use firstbeep_core::mission::{Card, Param};

use super::states::{Stretch, stretches};
use crate::course::Window;
use crate::drawing::Tone;
use crate::face::{Body, Face, Row};

/// Which part of the known time something was on, and how often it was switched on.
fn share_and_times(all: &[Stretch]) -> Option<(f64, usize)> {
    let known: Vec<&Stretch> = all.iter().filter(|stretch| stretch.state.is_some()).collect();
    let total: f64 = known.iter().map(|stretch| stretch.to - stretch.from).sum();
    let is_on = |stretch: &Stretch| stretch.state.is_some_and(|state| state > 0 && state != usize::MAX);
    let on: f64 = known.iter().filter(|stretch| is_on(stretch)).map(|stretch| stretch.to - stretch.from).sum();
    // What was on already has not been switched on in this time.
    let pairs = known.iter().zip(known.iter().skip(1));
    let times = pairs.filter(|(before, now)| !is_on(before) && is_on(now)).count();
    // Nothing added up is minus zero.
    (total > 0.0).then(|| (on.max(0.0) / total, times))
}

pub fn duty(ground: &Ground, card: &Card) -> Face {
    let window = Window::last(&ground.history, card.minutes);
    let row = |param: &Param| {
        let found = share_and_times(&stretches(&ground.history, *param, window));
        // What counts as on, where it is called something else.
        let on = param.states.get(1).copied().unwrap_or_default();
        Row {
            name: param.name.into(),
            sub: if on == "ON" { String::new() } else { on.into() },
            share: Some(found.map_or(0.0, |(share, _)| share)),
            value: found.map_or("—".into(), |(share, _)| format!("{:.0} %", share * 100.0)),
            note: found.map_or(String::new(), |(_, times)| format!("{times}×")),
            tone: Tone::Line(0),
            opens: Some(*param),
            ..Row::default()
        }
    };
    Face {
        title: "On time".into(),
        sub: format!("last {}", format::span(f64::from(card.minutes) * 60.0)),
        body: Body::Rows(card.params.iter().map(row).collect()),
        ..Face::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn silence_counts_neither_as_on_nor_as_off() {
        let stretch = |from, to, state| Stretch { from, to, state };
        let all = [
            stretch(0.0, 10.0, Some(1)),
            stretch(10.0, 40.0, Some(0)),
            stretch(40.0, 90.0, None),
            stretch(90.0, 110.0, Some(2)),
        ];
        assert_eq!(share_and_times(&all), Some((0.5, 1)));
        assert_eq!(share_and_times(&all[2..3]), None);
    }
}
