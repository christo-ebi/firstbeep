use firstbeep_core::ground::{Ground, SentCommand};
use firstbeep_core::mission::{Card, Param};

use crate::course::least_range;
use crate::drawing::{Drawing, Place, Range, Style, Tone, upright};
use crate::face::{Body, Face};
use crate::numbers::{lowest_and_highest, quantiles, spread};
use crate::words::signed;

const BEFORE: f64 = 5.0;
const AFTER: f64 = 30.0;
/// Runs that are laid on top of each other.
const RUNS: usize = 6;

/// Values around a command, from [`BEFORE`] to [`AFTER`]. They end with the next
/// command to the same app, which would be taken for a part of this one.
fn around<'a>(ground: &'a Ground, param: Param, sent: &SentCommand) -> Option<&'a [f64]> {
    let is_next = |other: &&SentCommand| other.app == sent.app && other.left_the_ground() && other.t > sent.t;
    let next = ground.commands.iter().filter(is_next).map(|other| other.t).fold(f64::INFINITY, f64::min);
    let from = sent.t.floor() - BEFORE;
    let values = ground.history.between(param, from, (sent.t.floor() + AFTER).min(next));
    (from >= ground.history.first_t() && values.iter().any(|v| !v.is_nan())).then_some(values)
}

fn line(values: &[f64], range: Range) -> String {
    let mut path = String::new();
    for (i, value) in values.iter().enumerate().filter(|(_, v)| !v.is_nan()) {
        let x = i as f64 / (BEFORE + AFTER) * 100.0;
        path += &format!("{}{x:.1} {:.1}", if path.is_empty() { 'M' } else { 'L' }, range.y(*value));
    }
    path
}

/// The first seconds after sending in which this run was where no earlier one had been.
fn leaves(param: Param, now: &[f64], before: &[&[f64]]) -> Option<(f64, f64)> {
    /// A reaction can be seen a second earlier or later, depending on when it is reported.
    const LATER: usize = 1;
    // How much it changes from second to second. The median, so that the reaction itself
    // does not count as noise.
    let steps = before.iter().flat_map(|run| run.iter().zip(run.iter().skip(1)).map(|(a, b)| (a - b).abs()));
    let steps: Vec<f64> = steps.collect();
    let noise = quantiles(&steps, [0.5])?[0] * 1.4826 / std::f64::consts::SQRT_2;
    let small = (noise * 5.0).max(param.noise * 3.0).max(10f64.powi(-(param.decimals as i32)) * 1.5);
    let is_new = |(i, value): (usize, &f64)| {
        let near = before.iter().filter_map(|run| run.get(i.saturating_sub(LATER)..(i + LATER + 1).min(run.len())));
        let (low, high) = lowest_and_highest_of(near)?;
        (*value < low - small || *value > high + small).then_some(i as f64 - BEFORE)
    };
    let mut new = now.iter().enumerate().skip(BEFORE as usize).filter_map(is_new);
    let first = new.next()?;
    Some((first, new.next_back().unwrap_or(first)))
}

fn lowest_and_highest_of<'a>(parts: impl Iterator<Item = &'a [f64]>) -> Option<(f64, f64)> {
    let ranges = parts.filter_map(lowest_and_highest);
    ranges.reduce(|(low, high), (l, h)| (low.min(l), high.max(h)))
}

/// What was different this time: at the end, or else on the way there.
fn difference(param: Param, now: &[f64], before: &[&[f64]]) -> Option<String> {
    const END: usize = 5;
    let end = |values: &[f64]| spread(values.get((BEFORE + AFTER) as usize - END..)?);
    let (last, noise) = end(now)?;
    let ends: Vec<f64> = before.iter().filter_map(|values| Some(end(values)?.0)).collect();
    if ends.is_empty() {
        return Some("First time".into());
    }
    let usual = ends.iter().sum::<f64>() / ends.len() as f64;
    let varies = ends.iter().map(|end| (end - usual).abs()).fold(0.0, f64::max);
    let small = (varies + noise * 2.0).max(param.noise + param.swing).max(10f64.powi(-(param.decimals as i32)));
    let change = last - usual;
    if change.abs() > small * 1.5 {
        return Some(format!("{} compared with before", signed(param, change)));
    }
    Some(match leaves(param, now, before) {
        None => "As before".into(),
        Some((from, to)) if to - from < 1.0 => format!("Different {from:.0} s after sending"),
        Some((from, to)) => format!("Different {from:.0} to {to:.0} s after sending"),
    })
}

/// Every run of a command on top of each other, at the moment of sending.
pub fn again(ground: &Ground, card: &Card, param: Param) -> Face {
    let Some(command) = card.command else { return Face::default().nothing("Choose a command") };
    let face = Face { title: command.title.into(), sub: param.name.into(), opens: Some(param), ..Face::default() };
    let is_ours = |sent: &&SentCommand| sent.command == Some(command) && sent.left_the_ground();
    let Some(last) = ground.commands.iter().rev().find(is_ours) else {
        return face.nothing("This command has not been sent yet");
    };
    // ON and OFF do different things, so only the same arguments are compared.
    let is_same = |sent: &&SentCommand| is_ours(sent) && sent.args == last.args;
    let sent: Vec<&SentCommand> = ground.commands.iter().rev().filter(is_same).take(RUNS).collect();
    let runs: Vec<&[f64]> = sent.iter().filter_map(|sent| around(ground, param, sent)).collect();
    let Some((newest, older)) = runs.split_first() else {
        return face.nothing("No values around the last time it was sent");
    };
    let all = runs.iter().flat_map(|values| values.iter().copied());
    let Some(range) = Range::around(all, least_range(param)) else { return face };
    let mut drawing = Drawing::default();
    drawing.heights(range, &range.ticks(2), |v| param.number(v));
    let x = |seconds: f64| (BEFORE + seconds) / (BEFORE + AFTER) * 100.0;
    drawing.add(Tone::Quiet, Style::Thin, upright(x(0.0), 0.0, 100.0));
    let quiet: String = older.iter().map(|values| line(values, range)).collect();
    drawing.add(Tone::Quiet, Style::Line, quiet);
    drawing.add(Tone::Line(0), Style::Line, line(newest, range));
    drawing.label(Place::Below, x(0.0), 100.0, "TC");
    [10.0, 20.0].into_iter().for_each(|s| drawing.label(Place::Below, x(s), 100.0, format!("+{s} s")));
    let mut names = vec![(
        Tone::Line(0),
        if last.args.is_empty() { "Last time".to_string() } else { format!("{}, last time", last.args.join(" ")) },
    )];
    if !older.is_empty() {
        names.push((Tone::Quiet, format!("{} before", older.len())));
    }
    let is_whole = newest.len() as f64 > BEFORE + AFTER;
    let is_new = ground.history.last_t() - last.t < AFTER;
    let foot = match (is_whole, is_new) {
        (true, _) => difference(param, newest, older),
        // While it still goes on, nothing can be said about its end.
        (false, true) => Some("Under way".into()),
        (false, false) => Some("Cut short by the next command".into()),
    };
    Face { body: Body::Plot(drawing), names, foot: foot.into_iter().collect(), ..face }
}

#[cfg(test)]
mod tests {
    use super::*;
    use firstbeep_core::mission::demo::params::BUS_I;

    #[test]
    fn a_different_end_is_told_from_noise() {
        let run = |end: f64| -> Vec<f64> { (0..36).map(|i| if i < 6 { 1.3 } else { end }).collect() };
        let (usual, other) = (run(2.2), run(2.25));
        let before: Vec<&[f64]> = vec![&usual, &other];
        let text = |now: &[f64]| difference(BUS_I, now, &before).unwrap();
        assert_eq!(text(&run(2.24)), "As before");
        assert_eq!(text(&run(1.5)), "−0.72 A compared with before");
        // The same end, but the way there was not the same.
        let mut late = run(2.2);
        late[6..12].fill(1.3);
        assert_eq!(text(&late), "Different 2 to 6 s after sending");
        let mut peak = run(2.2);
        peak[20] = 5.0;
        assert_eq!(text(&peak), "Different 15 s after sending");
        assert_eq!(difference(BUS_I, &usual, &[]).unwrap(), "First time");
        assert_eq!(difference(BUS_I, &usual[..10], &before), None);
    }
}
