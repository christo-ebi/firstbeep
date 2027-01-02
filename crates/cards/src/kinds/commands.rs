//! Commands, and what became of them.

use firstbeep_core::format;
use firstbeep_core::ground::{Effect, Ground, Outcome, SentCommand};
use firstbeep_core::mission::{Card, Param};
use firstbeep_core::proto::Stage;

use crate::course::{Window, time_marks};
use crate::drawing::{Drawing, Range, Style, Tone, dot};
use crate::face::{Body, Face, Row};
use crate::numbers::quantiles;
use crate::words::signed;

fn outcome(command: &SentCommand) -> (Tone, &'static str) {
    match command.outcome {
        Outcome::Running if command.is_unheard() => (Tone::Ink, "Waiting"),
        Outcome::Running => (Tone::Ink, "Running"),
        Outcome::Done => (Tone::Ok, "Completed"),
        Outcome::Unconfirmed => (Tone::Stale, "Not confirmed"),
        Outcome::Failed => (Tone::Alarm, "Failed"),
        Outcome::TimedOut if command.is_unheard() => (Tone::Warning, "No answer"),
        Outcome::TimedOut => (Tone::Warning, "Not confirmed"),
    }
}

/// The last commands, and the next ones that wait on board.
pub fn commands(ground: &Ground, card: &Card) -> Face {
    let now = ground.history.last_t();
    let next = ground.schedule.waiting().take(2).map(|activity| Row {
        name: activity.request.command.path(),
        value: format!("in {}", format::span((activity.release - now).max(0.0).round())),
        tone: Tone::Ink,
        ..Row::default()
    });
    let mut rows: Vec<Row> = next.collect();
    let last = ground.commands.iter().rev().take(super::rows(card).saturating_sub(rows.len())).map(|command| {
        let (tone, text) = outcome(command);
        Row {
            name: command.path(),
            sub: format::hhmm(command.t),
            value: text.into(),
            tone,
            opens: Some(command.shows()),
            ..Row::default()
        }
    });
    rows.extend(last);
    let face = Face { title: "Commands".into(), sub: "next and last".into(), ..Face::default() };
    match rows.is_empty() {
        true => face.nothing("No command has been sent yet"),
        false => Face { body: Body::Rows(rows), ..face },
    }
}

/// What changed after the last command, the quickest first.
pub fn after(ground: &Ground, card: &Card) -> Face {
    let newest = ground.commands.iter().rev().find(|command| command.left_the_ground());
    let Some(command) = newest else {
        return Face { title: "After a command".into(), ..Face::default() }.nothing("No command has been sent yet");
    };
    let mut changed = vec![];
    for param in Param::all() {
        if let Some(effect) = ground.effect_on(param)
            && let Some(after) = effect.after
        {
            changed.push((after, param, effect));
        }
    }
    changed.sort_by(|a, b| a.0.total_cmp(&b.0));
    let row = |(after, param, effect): (f64, Param, Effect)| {
        let (from, to) = (effect.from, effect.furthest);
        let change = match param.is_number() {
            true => signed(param, to - from),
            false => format!("{} → {}", param.number(from), param.number(to)),
        };
        Row {
            name: param.name.into(),
            sub: param.app.subsystem.key.into(),
            value: change,
            note: format!("after {after:.0} s{}", if effect.is_back { ", and back" } else { "" }),
            tone: Tone::of(ground.health.of(param)),
            opens: Some(param),
            ..Row::default()
        }
    };
    let rows: Vec<Row> = changed.into_iter().take(super::rows(card)).map(row).collect();
    let face = Face { title: format!("After TC {}", command.count), sub: command.path(), ..Face::default() };
    match rows.is_empty() {
        true => face.nothing("Nothing has changed since"),
        false => Face { body: Body::Rows(rows), ..face },
    }
}

/// Seconds until the spacecraft first said something about a command.
fn first_answer(command: &SentCommand) -> Option<f64> {
    let answers = Stage::ALL.into_iter().filter_map(|stage| *command.stages.get(stage));
    answers.map(|report| report.t - command.t).min_by(f64::total_cmp).map(|seconds| seconds.max(0.0))
}

/// How long each command waited for its first answer.
pub fn answer(ground: &Ground, card: &Card) -> Face {
    let window = Window::last(&ground.history, card.minutes);
    let sent = || ground.commands.iter().filter(|c| c.left_the_ground() && window.has(c.t));
    let answers: Vec<(f64, f64)> = sent().filter_map(|c| Some((window.x(c.t), first_answer(c)?))).collect();
    let silent: Vec<f64> =
        sent().filter(|c| c.outcome == Outcome::TimedOut && c.is_unheard()).map(|c| window.x(c.t)).collect();
    let span = format::span(f64::from(card.minutes) * 60.0);
    let face = Face { title: "Time to answer".into(), sub: format!("last {span}"), ..Face::default() };
    let times: Vec<f64> = answers.iter().map(|(_, seconds)| *seconds).collect();
    if times.is_empty() && silent.is_empty() {
        return face.nothing("No command was sent in this time");
    }
    let found = quantiles(&times, [0.5, 1.0]);
    let [usual, slowest] = found.unwrap_or([f64::NAN, 1.0]);
    let range = Range { low: 0.0, high: (slowest * 1.25).max(1.0) };
    let mut drawing = Drawing::default();
    drawing.heights(range, &range.ticks(2), |v| format!("{v:.1} s"));
    let (mut dots, mut crosses) = (String::new(), String::new());
    answers.iter().for_each(|(x, seconds)| dot(&mut dots, *x, range.y(*seconds)));
    silent.iter().for_each(|x| dot(&mut crosses, *x, 4.0));
    drawing.add(Tone::Line(0), Style::Dots, dots);
    drawing.add(Tone::Alarm, Style::Dots, crosses);
    drawing.times(window.from, window.to, time_marks(card.size));
    let mut names = vec![(Tone::Line(0), format!("Answered {}", answers.len()))];
    if !silent.is_empty() {
        names.push((Tone::Alarm, format!("No answer {}", silent.len())));
    }
    Face {
        value: Some(found.map_or(("—".into(), String::new()), |_| (format!("{usual:.1}"), "s".into()))),
        note: found.map_or("none was answered".into(), |_| format!("slowest {slowest:.1} s")),
        body: Body::Plot(drawing),
        names,
        ..face
    }
}
