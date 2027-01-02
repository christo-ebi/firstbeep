use firstbeep_core::ground::Ground;
use firstbeep_core::run::{TestRun, Verdict};

use crate::drawing::{Drawing, Style, Tone, rect};
use crate::face::{Body, Face};

/// The last run of each test of this session, in the order in which they ran.
fn latest(ground: &Ground) -> Vec<&TestRun> {
    let mut all: Vec<&TestRun> = vec![];
    for run in ground.tests.iter() {
        all.retain(|other| (&other.file, &other.name) != (&run.file, &run.name));
        all.push(run);
    }
    all
}

/// How the test scripts of this session ended.
pub fn tests(ground: &Ground) -> Face {
    let runs = latest(ground);
    let face = Face { title: "Tests".into(), sub: "this session".into(), ..Face::default() };
    if runs.is_empty() {
        return face.nothing("No test script has been run yet");
    }
    let verdict = |run: &TestRun| run.end.as_ref().map(|(verdict, ..)| *verdict);
    let has = |wanted: Option<Verdict>| runs.iter().filter(move |run| verdict(run) == wanted);
    let passed = has(Some(Verdict::Passed)).count();
    let bad: Vec<&&TestRun> = runs.iter().filter(|r| verdict(r).is_some_and(|v| v != Verdict::Passed)).collect();
    let width = 100.0 / runs.len().max(10) as f64;
    let mut drawing = Drawing::default();
    for (i, run) in runs.iter().enumerate() {
        let (tone, style) = match verdict(run) {
            Some(Verdict::Passed) => (Tone::Ok, Style::Fill),
            Some(Verdict::Failed) => (Tone::Alarm, Style::Fill),
            Some(_) => (Tone::Warning, Style::Fill),
            None => (Tone::Ink, Style::Shade),
        };
        let mut path = String::new();
        rect(&mut path, i as f64 * width + 0.5, 20.0, width - 1.0, 55.0);
        drawing.add(tone, style, path);
    }
    let named = |run: &TestRun| {
        let how = verdict(run).map_or("running", Verdict::label).to_lowercase();
        format!("{}: {how}", run.name)
    };
    let foot = bad.last().map(|run| named(run)).or_else(|| has(None).next().map(|run| named(run)));
    let chip = match bad.len() {
        0 => (Tone::Ok, "None failed".to_string()),
        count => (Tone::Alarm, format!("{count} not passed")),
    };
    Face {
        chip: Some(chip),
        value: Some((passed.to_string(), format!("of {} passed", runs.len()))),
        body: Body::Plot(drawing),
        foot: foot.into_iter().collect(),
        ..face
    }
}
