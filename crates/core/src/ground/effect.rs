use super::{CommandLog, History, SentCommand};
use crate::mission::Param;

/// Commands closer together than this are looked at as one group.
const GROUP: f64 = 10.0;

/// Seconds after the commands in which a change is looked for.
const LOOKED_AT: usize = 120;

/// How a value moved by itself before a command.
struct Course {
    /// Change in a second, if it clearly went somewhere.
    slope: f64,
    noise: f64,
}

impl Course {
    fn before(history: &History, param: Param, t: f64) -> Course {
        const SECONDS: f64 = 60.0;
        let values = history.between(param, t - SECONDS, t - 1.0);
        let points: Vec<(f64, f64)> =
            values.iter().enumerate().filter(|(_, v)| !v.is_nan()).map(|(i, v)| (i as f64, *v)).collect();
        if points.len() < 10 || !param.is_number() {
            return Course { slope: 0.0, noise: 0.0 };
        }
        let n = points.len() as f64;
        let (x, y) = points.iter().fold((0.0, 0.0), |(x, y), p| (x + p.0 / n, y + p.1 / n));
        let (xx, xy) =
            points.iter().fold((0.0, 0.0), |(xx, xy), p| (xx + (p.0 - x).powi(2), xy + (p.0 - x) * (p.1 - y)));
        let noise = |slope: f64| (points.iter().map(|p| (p.1 - y - slope * (p.0 - x)).powi(2)).sum::<f64>() / n).sqrt();
        let slope = xy / xx.max(1e-9);
        // A little slope is only noise, and would grow to something in two minutes.
        let is_clear = (slope * SECONDS).abs() > 4.0 * noise(slope);
        let slope = if is_clear { slope } else { 0.0 };
        Course { slope, noise: noise(slope) }
    }
}

/// How a value moved after commands were sent. This is timing only: it does not
/// prove which command, if any, caused the change.
#[derive(Clone, PartialEq, Debug)]
pub struct Effect {
    /// Sequence count of the last command sent before the change, or of the
    /// latest one if there is no change yet.
    pub count: u16,
    pub path: String,
    pub sent: f64,
    /// Value before the commands.
    pub from: f64,
    /// Seconds from that command to the first clearly different value.
    pub after: Option<f64>,
    /// The value furthest from the old one, in the time that was looked at.
    pub furthest: f64,
    /// It has returned to where it was.
    pub is_back: bool,
    /// Other commands sent shortly before, which may also be the reason.
    pub also: Vec<u16>,
}

/// Looks at the latest commands to *any* subsystem. One subsystem often affects another,
/// such as a transmitter that loads the power bus.
pub(super) fn find(history: &History, commands: &CommandLog, param: Param) -> Option<Effect> {
    let newest = commands.iter().rev().find(|c| c.left_the_ground())?;
    let recent = commands.iter().rev().filter(|c| c.left_the_ground());
    let group: Vec<&SentCommand> = recent.take_while(|c| newest.t - c.t <= GROUP).collect();
    let first = group.last()?;
    // The second in which the first command was sent still shows the old value.
    let start = (first.t.floor()).max(history.first_t());
    let values = history.since(param, start);
    let from = match values.first() {
        Some(value) if !value.is_nan() => *value,
        _ => value_before(history, param, start)?,
    };
    // What goes on as it did before the command is no effect of it.
    let usual = Course::before(history, param, start);
    let differs = |i: usize, value: f64| {
        // Beyond the parameter's own ripple and noise.
        let small = if param.is_number() { param.swing * 2.0 + param.noise * 3.0 } else { 0.5 };
        let least = if param.is_number() { 10f64.powi(-(param.decimals as i32)) } else { 0.5 };
        (value - from - usual.slope * i as f64).abs() > small.max(usual.noise * 4.0).max(least)
    };
    // Much later, nobody could say that it was the command.
    let looked_at = values.get(..LOOKED_AT.min(values.len())).unwrap_or(values);
    let known = || looked_at.iter().enumerate().skip(1).filter(|(_, v)| !v.is_nan());
    let at = known().find(|(i, v)| differs(*i, **v)).map(|(i, _)| i);
    let changed = at.map(|i| start + i as f64);
    let furthest = known().map(|(_, v)| *v).max_by(|a, b| (a - from).abs().total_cmp(&(b - from).abs()));
    let is_back = at.is_some() && known().next_back().is_some_and(|(i, v)| !differs(i, *v));

    let was_before = |c: &&&SentCommand| changed.is_none_or(|t| c.t <= t);
    let near = group.iter().find(was_before).unwrap_or(first);
    let others = group.iter().filter(was_before).filter(|c| c.id != near.id && changed.is_some());
    Some(Effect {
        count: near.count,
        path: near.path(),
        sent: near.t,
        from,
        after: changed.map(|t| (t - near.t).max(0.0)),
        furthest: furthest.unwrap_or(from),
        is_back,
        also: others.map(|c| c.count).collect(),
    })
}

/// The last value received before `t`.
fn value_before(history: &History, param: Param, t: f64) -> Option<f64> {
    let all = history.since(param, history.first_t());
    let earlier = all.get(..(t - history.first_t()) as usize)?;
    earlier.iter().rev().find(|v| !v.is_nan()).copied()
}
