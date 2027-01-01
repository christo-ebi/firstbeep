//! How good the connection is, and what is wrong with it.
//!
//! Whoever looks at old values has to know that, and why. The network, the server
//! and this device call for different remedies, so they are told apart.

use std::collections::VecDeque;

use firstbeep_link::web::TOO_LATE;

/// Why data is late.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Cause {
    /// Every message takes long.
    Delay,
    /// More data comes than the connection can carry.
    Volume,
    /// This device does not get through with the work.
    Device,
}

/// What is wrong with the connection.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Trouble {
    /// This device has no network at all.
    NoNetwork,
    /// The connection is there, but nothing has come for so many seconds.
    Silent(u32),
    /// There is no connection, for so many seconds.
    Broken(u32),
    /// What comes is so many seconds old.
    Late(u32, Cause),
    /// An answer takes so many tenths of a second.
    Slow(u32),
    /// It broke so often within the last minutes.
    Unsteady(usize),
}

impl Trouble {
    /// Whether values are too old to act on them.
    pub fn is_serious(self) -> bool {
        match self {
            Trouble::NoNetwork | Trouble::Silent(_) | Trouble::Broken(_) => true,
            Trouble::Late(seconds, _) => f64::from(seconds) >= TOO_LATE,
            Trouble::Slow(_) | Trouble::Unsteady(_) => false,
        }
    }
}

/// Above the first number something is worth telling, and below the second it is
/// over. Otherwise the message would come and go.
const LATE: (f64, f64) = (2.0, 1.2);
const SLOW: (f64, f64) = (1.5, 0.8);
/// So many breaks within this time, in seconds, make a connection unsteady.
const UNSTEADY: usize = 3;
const REMEMBERED: f64 = 120.0;
/// What is not serious is told once it has lasted for so many seconds, because a
/// hiccup is no news. Then it stays for a while after it was last seen. Otherwise a
/// connection at the limit would make the page jump.
const LASTS: f64 = 2.0;
const STAYS: f64 = 6.0;

#[derive(Default)]
pub(super) struct Quality {
    /// How old the last word of the server was when it came, and is by now.
    late: f64,
    age: f64,
    /// How long the last answers took, and since when one is awaited.
    waits: VecDeque<f64>,
    asked: Option<f64>,
    breaks: VecDeque<f64>,
    is_late: bool,
    is_slow: bool,
    /// Since when something has been wrong.
    since: Option<f64>,
    /// What was last told that is not serious, and when it was last seen.
    told: Option<(Trouble, f64)>,
    /// How far this device is behind with its work.
    behind: f64,
    /// Bytes a second, by the last part of the past that was loaded.
    pub speed: Option<f64>,
}

impl Quality {
    pub fn heard(&mut self, late: f64) {
        self.late = late.max(0.0);
    }

    /// The server speaks once a second, so its last word is up to a second old.
    /// If it is older, the next one is late as well.
    pub fn has_age(&mut self, age: f64) {
        self.age = age - 1.2;
    }

    pub fn asked(&mut self, now: f64) {
        self.asked.get_or_insert(now);
    }

    pub fn answered(&mut self, took: f64) {
        self.asked = None;
        self.waits.push_back(took.max(0.0));
        if self.waits.len() > 5 {
            self.waits.pop_front();
        }
    }

    pub fn broke(&mut self, now: f64) {
        self.breaks.push_back(now);
        self.connected();
    }

    /// Forgets what belongs to the connection before.
    pub fn connected(&mut self) {
        (self.late, self.age, self.asked) = (0.0, 0.0, None);
        (self.since, self.told) = (None, None);
        self.waits.clear();
    }

    pub fn is_behind_by(&mut self, seconds: f64) {
        self.behind = seconds;
    }

    /// How long an answer takes. The quickest of the last ones, because a single
    /// slow one means nothing.
    pub fn wait(&self, now: f64) -> Option<f64> {
        let quickest = self.waits.iter().copied().reduce(f64::min);
        let open = self.asked.map(|asked| now - asked);
        match (quickest, open) {
            (Some(quickest), Some(open)) if open > quickest => Some(open.min(quickest.max(open / 2.0))),
            (None, open) => open,
            (quickest, _) => quickest,
        }
    }

    pub fn late(&self) -> f64 {
        self.late.max(self.age).max(self.behind)
    }

    /// The most important trouble of a connection that is there, if it is worth telling.
    pub fn trouble(&mut self, now: f64) -> Option<Trouble> {
        let trouble = self.present_trouble(now);
        let Some(trouble) = trouble else {
            self.since = None;
            self.told = self.told.filter(|(_, seen)| now - seen < STAYS);
            return self.told.map(|(trouble, _)| trouble);
        };
        let has_lasted = now - *self.since.get_or_insert(now) >= LASTS;
        if trouble.is_serious() {
            self.told = None;
            return Some(trouble);
        }
        if has_lasted || self.told.is_some() || matches!(trouble, Trouble::Unsteady(_)) {
            self.told = Some((trouble, now));
        }
        self.told.map(|(trouble, _)| trouble)
    }

    fn present_trouble(&mut self, now: f64) -> Option<Trouble> {
        while self.breaks.front().is_some_and(|t| now - t > REMEMBERED) {
            self.breaks.pop_front();
        }
        let (late, wait) = (self.late(), self.wait(now).unwrap_or(0.0));
        self.is_late = late > if self.is_late { LATE.1 } else { LATE.0 };
        self.is_slow = wait > if self.is_slow { SLOW.1 } else { SLOW.0 };
        if self.is_late {
            let cause = match () {
                () if self.behind > self.late.max(self.age) => Cause::Device,
                // An answer goes there and back.
                () if self.waits.iter().copied().fold(f64::INFINITY, f64::min) > late => Cause::Delay,
                () => Cause::Volume,
            };
            return Some(Trouble::Late(late as u32, cause));
        }
        if self.is_slow {
            return Some(Trouble::Slow((wait * 10.0) as u32));
        }
        (self.breaks.len() >= UNSTEADY).then_some(Trouble::Unsteady(self.breaks.len()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What is told after something has been so for a while.
    fn told(quality: &mut Quality, at: f64) -> Option<Trouble> {
        quality.trouble(at);
        quality.trouble(at + STAYS)
    }

    #[test]
    fn what_is_wrong_is_told_apart() {
        let mut quality = Quality::default();
        quality.answered(0.08);
        quality.heard(0.05);
        assert_eq!(told(&mut quality, 10.0), None);
        quality.is_behind_by(3.0);
        assert_eq!(told(&mut quality, 20.0), Some(Trouble::Late(3, Cause::Device)));
        quality.is_behind_by(0.0);
        // It does not become less by waiting.
        quality.has_age(9.4);
        assert_eq!(quality.trouble(30.0), Some(Trouble::Late(8, Cause::Volume)));
        quality.connected();
        quality.answered(5.0);
        assert_eq!(told(&mut quality, 40.0), Some(Trouble::Slow(50)));
        quality.heard(2.5);
        assert_eq!(told(&mut quality, 50.0), Some(Trouble::Late(2, Cause::Delay)));
        [60.0, 80.0, 100.0].iter().for_each(|t| quality.broke(*t));
        assert_eq!(quality.trouble(101.0), Some(Trouble::Unsteady(3)));
        assert_eq!(quality.trouble(181.0), None);
    }

    #[test]
    fn a_hiccup_is_not_told_and_a_message_does_not_come_and_go() {
        let mut quality = Quality::default();
        quality.heard(3.0);
        assert_eq!(quality.trouble(10.0), None);
        quality.heard(0.1);
        assert_eq!(quality.trouble(11.0), None);
        quality.heard(3.0);
        assert_eq!((quality.trouble(12.0), quality.trouble(14.0).is_some()), (None, true));
        // It gets better and worse again.
        quality.heard(0.1);
        assert!(quality.trouble(19.0).is_some());
        quality.heard(2.2);
        assert!(quality.trouble(20.0).is_some());
        quality.heard(0.1);
        assert!(quality.trouble(25.0).is_some() && quality.trouble(27.0).is_none());
        // What is serious is told at once, and no longer than it is so.
        quality.heard(6.3);
        assert!(quality.trouble(30.0).is_some_and(Trouble::is_serious));
        quality.heard(0.1);
        assert_eq!(quality.trouble(30.5), None);
    }

    #[test]
    fn an_answer_that_does_not_come_counts() {
        let mut quality = Quality::default();
        quality.answered(0.1);
        quality.asked(10.0);
        quality.asked(11.0);
        assert_eq!((quality.wait(9.0), quality.wait(14.0)), (Some(0.1), Some(2.0)));
        quality.answered(0.1);
        assert_eq!(quality.wait(14.1), Some(0.1));
    }
}
