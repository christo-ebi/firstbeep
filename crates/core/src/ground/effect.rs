use super::{CommandLog, History, SentCommand};
use crate::mission::Param;

/// Commands closer together than this are looked at as one group.
const GROUP: f64 = 10.0;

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
        Some(value) if !value.is_nan() => f64::from(*value),
        _ => value_before(history, param, start)?,
    };
    // Beyond the parameter's own ripple and noise.
    let small = if param.is_number() { param.swing * 2.0 + param.noise * 3.0 } else { 0.5 };
    let changed = values.iter().skip(1).position(|v| (f64::from(*v) - from).abs() > small);
    let changed = changed.map(|i| start + 1.0 + i as f64);

    let was_before = |c: &&&SentCommand| changed.is_none_or(|t| c.t <= t);
    let near = group.iter().find(was_before).unwrap_or(first);
    let others = group.iter().filter(was_before).filter(|c| c.id != near.id && changed.is_some());
    Some(Effect {
        count: near.count,
        path: near.path(),
        sent: near.t,
        from,
        after: changed.map(|t| t - near.t),
        also: others.map(|c| c.count).collect(),
    })
}

/// The last value received before `t`.
fn value_before(history: &History, param: Param, t: f64) -> Option<f64> {
    let all = history.since(param, history.first_t());
    let earlier = all.get(..(t - history.first_t()) as usize)?;
    earlier.iter().rev().find(|v| !v.is_nan()).map(|v| f64::from(*v))
}
