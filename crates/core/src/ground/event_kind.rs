//! The kinds of events, for filters and symbols: who raised an event, and how
//! serious it is.

use firstbeep_proto::Severity;

use super::{Event, check_name};
use crate::mission::messages::profile;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct EventKind {
    pub level: Severity,
    /// A check made here, not an event that a subsystem sent.
    pub from_ground: bool,
}

impl EventKind {
    pub fn of(event: &Event) -> EventKind {
        EventKind { level: event.severity, from_ground: event.from_ground }
    }

    /// Kinds of events that subsystems send in the standard in use, most severe first.
    pub fn from_subsystems() -> Vec<EventKind> {
        profile().severities().iter().map(|&level| EventKind { level, from_ground: false }).collect()
    }

    /// Kinds of checks the ground makes, most severe first.
    pub fn ground_checks() -> Vec<EventKind> {
        let levels = Severity::ALL.into_iter().filter(|level| check_name(*level).is_some());
        levels.map(|level| EventKind { level, from_ground: true }).collect()
    }

    pub fn name(self) -> &'static str {
        let check = check_name(self.level).filter(|_| self.from_ground);
        check.unwrap_or_else(|| profile().level_name(self.level))
    }
}
