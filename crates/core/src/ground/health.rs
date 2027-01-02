use firstbeep_proto::Severity;

use crate::mission::{Health, Param, Table};

/// Samples a new state must hold for, so that noise at a limit does not flood
/// the event list.
const HOLD_FOR: u8 = 3;

#[derive(Clone, Copy)]
struct State {
    current: Health,
    /// What it becomes if that lasts, and for how many values it has.
    next: Health,
    seen: u8,
}

/// Compares every value with its limits.
pub struct HealthMonitor {
    states: Table<Param, State>,
}

/// A parameter crossed a limit.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) struct Crossing(Health);

impl Crossing {
    pub fn severity(self) -> Severity {
        match self.0 {
            Health::Alarm => Severity::High,
            Health::Warning => Severity::Medium,
            Health::Nominal | Health::Stale => Severity::Info,
        }
    }

    pub fn text(self, param: Param, value: f64) -> String {
        let what = match self.0 {
            Health::Alarm => "is outside its alarm limit",
            Health::Warning => "is outside its warning limit",
            Health::Nominal | Health::Stale => "is back within limits",
        };
        format!("{} {what} ({})", param.name, param.text(value))
    }
}

impl HealthMonitor {
    pub(super) fn new() -> Self {
        // Nothing is known before the first value.
        HealthMonitor { states: Table::filled(|| State { current: Health::Stale, next: Health::Stale, seen: 0 }) }
    }

    pub fn of(&self, param: Param) -> Health {
        self.states[param].current
    }

    /// Takes a new value. Returns a crossing if the state changed. One that does not come
    /// again by itself counts at once.
    pub(super) fn check(&mut self, param: Param, value: f64, comes_again: bool) -> Option<Crossing> {
        let state = &mut self.states[param];
        let now = param.health_of(value);
        if now == state.current {
            state.seen = 0;
            return None;
        }
        // A value can go to and fro between warning and alarm. All of these count, and
        // it becomes what all of them were at least.
        let is_worse = now > state.current;
        if state.seen == 0 || is_worse != (state.next > state.current) {
            (state.next, state.seen) = (now, 0);
        }
        state.next = if is_worse { state.next.min(now) } else { state.next.max(now) };
        state.seen += 1;
        // The first value after silence counts at once.
        let was_stale = state.current == Health::Stale;
        if state.seen < HOLD_FOR && !was_stale && comes_again {
            return None;
        }
        let now = if was_stale { now } else { state.next };
        (state.current, state.seen) = (now, 0);
        let is_event = !was_stale || now != Health::Nominal;
        is_event.then_some(Crossing(now))
    }

    /// Nothing has arrived for a while.
    pub(super) fn lose(&mut self, param: Param) {
        self.states[param] = State { current: Health::Stale, next: Health::Stale, seen: 0 };
    }
}

/// What the ground calls its own checks, so that they are not taken for events
/// that a subsystem sent. None where the ground raises nothing of that level.
pub fn check_name(level: Severity) -> Option<&'static str> {
    match level {
        Severity::High => Some("Alarm"),
        Severity::Medium => Some("Warning"),
        Severity::Info => Some("Recovered"),
        Severity::Low => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mission::demo::params::BUS_V;

    #[test]
    fn a_crossing_must_last_and_is_reported_once() {
        let mut monitor = HealthMonitor::new();
        let mut feed =
            |values: &[f64]| values.iter().filter_map(|v| monitor.check(BUS_V, *v, true)).collect::<Vec<_>>();
        assert_eq!(feed(&[28.0, 21.0, 28.0, 21.0, 21.0]), []);
        assert_eq!(feed(&[21.0, 21.0, 21.0]), [Crossing(Health::Alarm)]);
        assert_eq!(feed(&[28.0, 28.0, 28.0]), [Crossing(Health::Nominal)]);
        assert_eq!(monitor.check(BUS_V, 21.0, false), Some(Crossing(Health::Alarm)));
    }

    #[test]
    fn hopping_between_warning_and_alarm_is_not_overlooked() {
        let mut monitor = HealthMonitor::new();
        let mut feed =
            |values: &[f64]| values.iter().filter_map(|v| monitor.check(BUS_V, *v, true)).collect::<Vec<_>>();
        assert_eq!(feed(&[28.0, 23.0, 21.0, 23.0]), [Crossing(Health::Warning)]);
        assert_eq!(feed(&[21.0, 21.0, 21.0]), [Crossing(Health::Alarm)]);
        // On the way back it stays as bad as the worst of the last three.
        assert_eq!(feed(&[28.0, 23.0, 28.0]), [Crossing(Health::Warning)]);
        assert_eq!(feed(&[28.0, 28.0, 28.0]), [Crossing(Health::Nominal)]);
        assert_eq!(monitor.check(BUS_V, 21.0, false), Some(Crossing(Health::Alarm)));
    }

    #[test]
    fn silence_is_stale_and_bad_news_afterwards_is_not_delayed() {
        let mut monitor = HealthMonitor::new();
        assert_eq!(monitor.of(BUS_V), Health::Stale);
        monitor.check(BUS_V, 28.0, true);
        monitor.lose(BUS_V);
        assert_eq!(monitor.of(BUS_V), Health::Stale);
        assert_eq!(monitor.check(BUS_V, 10.0, true), Some(Crossing(Health::Alarm)));
    }
}
