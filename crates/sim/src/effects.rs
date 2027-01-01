//! What can happen to the spacecraft and its link, besides commands. Played on
//! request, or planned for later.

use firstbeep_core::mission::demo::params;
use firstbeep_core::mission::{Param, Subsystem};

use super::Simulator;

/// Something that happens for a while, and then ends by itself.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Effect {
    /// A value moves to another one. `tau` is how fast, in seconds.
    Drift { param: Param, target: f64, tau: f64, seconds: f64 },
    /// A sensor repeats its last value.
    Freeze { param: Param, seconds: f64 },
    /// A subsystem sends and receives nothing.
    Silence { subsystem: Subsystem, seconds: f64 },
    /// So many packets get lost or damaged on the way, as shares of 1.
    BadLink { lost: f64, damaged: f64, seconds: f64 },
}

/// A problem with a name, for who only wants to see some.
pub struct Problem {
    pub title: &'static str,
    pub param: Param,
    pub target: f64,
    pub tau: f64,
    pub seconds: f64,
}

pub static PROBLEMS: &[Problem] = &[
    Problem { title: "Computer board overheats", param: params::OBC_T, target: 74.0, tau: 25.0, seconds: 110.0 },
    Problem { title: "Bus voltage drops", param: params::BUS_V, target: 21.2, tau: 4.0, seconds: 35.0 },
    Problem { title: "Radio signal fades", param: params::RSSI, target: -117.0, tau: 4.0, seconds: 35.0 },
    Problem { title: "Wheel spins too fast", param: params::WHEEL, target: 6700.0, tau: 9.0, seconds: 50.0 },
    Problem { title: "Processor overloads", param: params::CPU, target: 104.0, tau: 3.0, seconds: 40.0 },
    Problem { title: "Amplifier overheats", param: params::PA_T, target: 82.0, tau: 30.0, seconds: 130.0 },
];

impl Problem {
    pub fn effect(&self) -> Effect {
        Effect::Drift { param: self.param, target: self.target, tau: self.tau, seconds: self.seconds }
    }
}

/// Share of reports that get lost or damaged when nothing is wrong.
pub(super) const USUAL_LOSSES: (f64, f64) = (0.002, 0.003);

/// An effect, and when it ends.
#[derive(Clone, Copy)]
pub(super) struct Active {
    pub effect: Effect,
    pub until: f64,
}

impl Simulator {
    pub fn play(&mut self, effect: Effect, now: f64) {
        let seconds = match effect {
            Effect::Silence { subsystem, seconds } => return self.switch_off(subsystem, now + seconds),
            Effect::Drift { seconds, .. } | Effect::Freeze { seconds, .. } | Effect::BadLink { seconds, .. } => seconds,
        };
        // The newer one of a kind replaces the older.
        self.active.retain(|active| !is_about_the_same(&active.effect, &effect));
        self.active.push(Active { effect, until: now + seconds });
    }

    /// Plays it at a later time.
    pub fn plan(&mut self, t: f64, effect: Effect) {
        self.planned.push((t, effect));
    }

    /// Ends all that is played or planned. Values find their way back.
    pub fn calm_down(&mut self, now: f64) {
        self.active.clear();
        self.planned.clear();
        Subsystem::all().for_each(|subsystem| self.offline_until[subsystem] = self.offline_until[subsystem].min(now));
    }

    /// Starts what is due, and ends what is over.
    pub(super) fn play_planned(&mut self, t: f64) {
        let (due, later) = std::mem::take(&mut self.planned).into_iter().partition(|(at, _)| *at <= t);
        self.planned = later;
        let due: Vec<(f64, Effect)> = due;
        due.into_iter().for_each(|(at, effect)| self.play(effect, at));
        self.active.retain(|active| t < active.until);
    }

    /// Where a value moves to instead of its usual target, and how fast.
    pub(super) fn drift_of(&self, wanted: Param) -> Option<(f64, f64)> {
        self.active.iter().find_map(|active| match active.effect {
            Effect::Drift { param, target, tau, .. } if param == wanted => Some((target, tau)),
            _ => None,
        })
    }

    pub(super) fn is_frozen(&self, wanted: Param) -> bool {
        self.active.iter().any(|active| matches!(active.effect, Effect::Freeze { param, .. } if param == wanted))
    }

    /// Shares of packets that are lost and damaged right now.
    pub(super) fn losses(&self) -> (f64, f64) {
        let bad = self.active.iter().find_map(|active| match active.effect {
            Effect::BadLink { lost, damaged, .. } => Some((lost, damaged)),
            _ => None,
        });
        bad.unwrap_or(USUAL_LOSSES)
    }
}

fn is_about_the_same(one: &Effect, other: &Effect) -> bool {
    match (one, other) {
        (Effect::Drift { param: a, .. }, Effect::Drift { param: b, .. })
        | (Effect::Freeze { param: a, .. }, Effect::Freeze { param: b, .. }) => a == b,
        (Effect::BadLink { .. }, Effect::BadLink { .. }) => true,
        _ => false,
    }
}
