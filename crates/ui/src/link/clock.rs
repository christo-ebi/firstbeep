//! How far the server's clock is ahead of the one of this device.
//!
//! A message tells the server's time when it was sent, but not how long it was on
//! its way. Without care, a late message makes the server's clock look slow, and
//! old data look new. So this keeps the bounds that every message gives: it cannot
//! have arrived before it was sent, nor have been sent before it was asked for.

/// Clocks run apart by less than this, in seconds a second.
const DRIFT: f64 = 0.001;

#[derive(Clone, Copy, Debug)]
pub(super) struct ServerClock {
    /// The server is ahead by at least and at most this.
    least: f64,
    most: f64,
    /// When this was last worked out, by the clock of this device.
    at: f64,
}

impl Default for ServerClock {
    fn default() -> ServerClock {
        ServerClock { least: f64::NEG_INFINITY, most: f64::INFINITY, at: 0.0 }
    }
}

impl ServerClock {
    /// The server's clock showed `server` in a message that has arrived now. If it
    /// is an answer, `asked` is when it was asked for.
    pub fn take(&mut self, server: f64, asked: Option<f64>, now: f64) {
        let (least, most) = (server - now, asked.map_or(f64::INFINITY, |asked| server - asked));
        let drift = (now - self.at).max(0.0) * DRIFT;
        self.at = now;
        self.least = (self.least - drift).max(least);
        self.most = (self.most + drift).min(most);
        if self.least > self.most {
            // One of the clocks was set.
            (self.least, self.most) = (least, most);
        }
    }

    /// By how much the server's clock is ahead, as far as is known.
    pub fn ahead(&self) -> f64 {
        match (self.least.is_finite(), self.most.is_finite()) {
            (true, true) => f64::midpoint(self.least, self.most),
            (true, false) => self.least,
            _ => 0.0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn late_messages_do_not_set_the_clock_back() {
        let mut clock = ServerClock::default();
        // The server is 100 s ahead, and an answer takes 0.2 s.
        clock.take(1100.1, Some(1000.0), 1000.2);
        assert!((clock.ahead() - 100.0).abs() < 0.11);
        // From now on, everything is 20 s late, also the answers.
        for second in 1..600 {
            let now = 1000.0 + f64::from(second);
            clock.take(now + 80.0, None, now);
            clock.take(now + 90.0, Some(now - 20.0), now);
        }
        assert!((clock.ahead() - 100.0).abs() < 0.7, "{}", clock.ahead());
    }

    #[test]
    fn a_clock_that_was_set_is_noticed() {
        for step in [-3600.0, -5.0, 5.0, 3600.0] {
            let mut clock = ServerClock::default();
            clock.take(50.05, Some(50.0), 50.1);
            // This device's clock jumps.
            clock.take(60.05, Some(60.0 + step), 60.1 + step);
            assert!((clock.ahead() + step).abs() < 0.1, "{step}: {}", clock.ahead());
        }
    }
}
