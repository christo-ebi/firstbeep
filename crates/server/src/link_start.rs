//! Decides when the packets that start the link are sent again.
//!
//! Some spacecraft send nothing until they are told to, also after a restart. So
//! while nothing arrives, they are told again: soon at first, then less often.

use std::time::{Duration, Instant};

/// Silence that is not unusual.
const SILENCE: Duration = Duration::from_secs(6);
const LONGEST: Duration = Duration::from_secs(60);

pub struct LinkStart {
    /// When something was last heard or tried.
    since: Instant,
    pause: Duration,
}

impl LinkStart {
    pub fn new() -> LinkStart {
        LinkStart { since: Instant::now(), pause: SILENCE }
    }

    /// Telemetry has arrived.
    pub fn hear(&mut self) {
        *self = LinkStart::new();
    }

    pub fn is_due(&mut self) -> bool {
        self.is_due_at(Instant::now())
    }

    fn is_due_at(&mut self, now: Instant) -> bool {
        let is_due = now.saturating_duration_since(self.since) >= self.pause;
        if is_due {
            (self.since, self.pause) = (now, (self.pause * 2).min(LONGEST));
        }
        is_due
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_is_tried_less_and_less_often_until_something_is_heard() {
        let mut start = LinkStart::new();
        let begin = start.since;
        let tries = |start: &mut LinkStart, from: u64| -> Vec<u64> {
            (from..from + 300).filter(|s| start.is_due_at(begin + Duration::from_secs(*s))).collect()
        };
        assert_eq!(tries(&mut start, 0), [6, 18, 42, 90, 150, 210, 270]);
        start.hear();
        assert!(!start.is_due());
        assert_eq!(start.pause, SILENCE);
    }
}
