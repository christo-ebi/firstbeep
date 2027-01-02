//! Every kind of card, on an hour of the simulated spacecraft.
#![allow(clippy::unwrap_used, clippy::indexing_slicing, reason = "a test may stop at the first surprise")]

use firstbeep_cards::{Body, Drawing, Face, Window, face, panels};
use firstbeep_core::ground::Ground;
use firstbeep_core::language::parse;
use firstbeep_core::mission::demo::params;
use firstbeep_core::mission::{Card, Command, Kind, Size};
use firstbeep_sim::history;

const START: f64 = 1_798_621_200.0;

/// The spacecraft after some of its hour.
fn ground(seconds: f64) -> Ground {
    let begin = START - history::SECONDS;
    let mut ground = Ground::new(Box::new(history::spacecraft(START)), begin);
    let mut commands = history::commands(START).peekable();
    let mut now = begin;
    while now <= begin + seconds {
        while let Some((t, request)) = commands.next_if(|(t, _)| *t <= now) {
            ground.send(request, t);
        }
        ground.poll(now);
        now += 0.5;
    }
    ground
}

fn drawings(face: &Face) -> Vec<&Drawing> {
    match &face.body {
        Body::Plot(drawing) => vec![drawing],
        Body::Lanes(lanes) => lanes.iter().map(|lane| &lane.drawing).collect(),
        Body::Rows(rows) => rows.iter().filter_map(|row| row.spark.as_ref()).collect(),
        Body::None | Body::Nothing(_) => vec![],
    }
}

/// Nothing may be drawn where no number is, or far outside.
fn check(face: &Face, what: &str) {
    for drawing in drawings(face) {
        for shape in &drawing.shapes {
            assert!(!shape.path.contains("NaN") && !shape.path.contains("inf"), "{what}: {}", shape.path);
        }
        for label in &drawing.labels {
            let fits = |v: f64| (-5.0..=105.0).contains(&v);
            assert!(fits(label.x) && fits(label.y) && !label.text.contains("NaN"), "{what}: {label:?}");
        }
    }
    let texts = [&face.title, &face.sub, &face.note].into_iter().chain(&face.foot);
    texts.for_each(|text| assert!(!text.contains("NaN") && !text.contains("inf"), "{what}: {text}"));
}

#[test]
fn every_kind_shows_something_in_every_size_and_at_every_time() {
    for seconds in [0.0, 3.0, 400.0, 3600.0] {
        let ground = ground(seconds);
        for kind in Kind::ALL.iter().filter(|kind| **kind != Kind::Tiles) {
            for (size, _) in Size::ALL {
                for minutes in [1, 60, 240] {
                    let card = Card { size, minutes, ..Card::new(*kind).unwrap() };
                    let what = format!("{card:?} after {seconds} s");
                    let face = face(&ground, &card);
                    assert!(!face.title.is_empty() && face.body != Body::None, "{what}");
                    check(&face, &what);
                }
            }
        }
    }
}

#[test]
fn an_hour_is_enough_for_all_but_the_tests() {
    let ground = ground(3600.0);
    for kind in Kind::ALL.iter().filter(|kind| ![Kind::Tiles, Kind::Tests, Kind::Again].contains(kind)) {
        let face = face(&ground, &Card::new(*kind).unwrap());
        assert!(!matches!(face.body, Body::Nothing(_)), "{kind:?}: {:?}", face.body);
    }
}

#[test]
fn the_heater_shows_in_what_followed_it() {
    let mut ground = ground(3600.0);
    for minute in 0..3 {
        for (at, state) in [(0.0, "ON"), (40.0, "OFF")] {
            let begin = START + f64::from(minute) * 80.0 + at;
            ground.send(parse(&format!("EPS.SET_HEATER state={state}")).unwrap(), begin);
            (0..80).for_each(|i| ground.poll(begin + f64::from(i) / 2.0));
        }
    }
    let heater = Command::by_path("EPS.SET_HEATER");
    let card = Card { params: vec![params::BUS_I], command: heater, ..Card::new(Kind::Again).unwrap() };
    let again = face(&ground, &card);
    assert!(again.names.iter().any(|(_, name)| name.ends_with("before")), "{:?}", again.names);
    let after = face(&ground, &Card::new(Kind::After).unwrap());
    let Body::Rows(rows) = &after.body else { panic!("{after:?}") };
    let current = rows.iter().find(|row| row.name == "Bus current").unwrap();
    assert!(current.value.starts_with('−') && current.note.starts_with("after"), "{current:?}");
    let duty = Card { params: vec![params::HEATER], minutes: 4, ..Card::new(Kind::Duty).unwrap() };
    let Body::Rows(rows) = face(&ground, &duty).body else { panic!() };
    assert_eq!(rows[0].note, "3×");
    assert!((0.35..0.65).contains(&rows[0].share.unwrap()), "{rows:?}");
}

#[test]
fn panels_below_a_chart_agree_with_the_hour() {
    let ground = ground(3600.0);
    let history = &ground.history;
    let (window, overview) = panels::overview(history, params::BAT_TEMP);
    assert_eq!(window.from, history.first_t());
    assert!(overview.shapes.len() >= 2, "the line, and when it was too warm");
    // The heater test made it warmer than 38 °C once, and never warmer than 99 °C.
    let warns = |limit| panels::would_warn(history, params::BAT_TEMP, limit, true);
    assert_eq!((warns(38.0), warns(99.0)), (1, 0));
    let facts = panels::measured(history, params::BUS_V, START - 100.0, START - 220.0);
    assert_eq!(facts[0], ("A to B", "2 min".to_string()));
    assert_eq!(facts.len(), 6);
    assert_eq!(panels::measured(history, params::MODE, START - 9.0, START).len(), 1);
    let lanes = panels::switches(history, &[params::HEATER, params::MODE], Window { from: START - 900.0, to: START });
    assert!(lanes.iter().all(|lane| !lane.drawing.shapes.is_empty()));
    let (drawing, words) = panels::frequencies(&ground, params::BUS_I, START - 900.0, START).unwrap();
    assert!(!drawing.shapes.is_empty() && !words.is_empty());
}
