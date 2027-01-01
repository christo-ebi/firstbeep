//! What visitors can play: ordinary moments of a mission, and things that go
//! wrong. To add one, put an entry into the file it belongs to. Nothing else has
//! to change: the panel, the tests and the texts all follow from it.
//!
//! - `everyday`: all goes well
//! - `on_board`: something is wrong with the spacecraft
//! - `radio`: the way to the ground is bad
//! - `on_ground`: the trouble is on our side

mod everyday;
mod on_board;
mod on_ground;
mod radio;

use firstbeep_core::mission::Param;
use firstbeep_sim::Effect;

/// A short story with something to see.
pub struct Scenario {
    /// Names it in tests and in the address of the demo.
    pub id: &'static str,
    pub title: &'static str,
    /// What happens, in one sentence.
    pub about: &'static str,
    /// Where to look, and what for. The first page is opened at the start.
    pub look: &'static [Look],
    /// What happens, and how many seconds after the start.
    pub steps: &'static [(f64, Step)],
    /// When it is over, in seconds.
    pub seconds: f64,
}

pub struct Look {
    pub page: &'static str,
    pub text: &'static str,
}

pub enum Step {
    /// Something happens to the spacecraft or the link.
    Play(Effect),
    /// A command is sent, signed by the scenario.
    Send(&'static str),
    /// Something happens on the ground.
    Ground(Trouble),
}

/// What can go wrong on our side, for so many seconds.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Trouble {
    /// Every message arrives this much later.
    SlowNetwork {
        delay: f64,
        seconds: f64,
    },
    NoConnection {
        seconds: f64,
    },
    /// What arrives is shown but not kept.
    FullDisk {
        seconds: f64,
    },
    /// Nothing arrives, and nothing can be sent.
    NoRecorder {
        seconds: f64,
    },
    /// Datagrams come from an address that is not the spacecraft's.
    Strangers {
        count: u64,
    },
    /// Ben opens the page on his phone, and asks for control.
    BenAsks,
}

pub struct Group {
    pub title: &'static str,
    pub scenarios: &'static [Scenario],
}

/// From ordinary to odd.
pub const GROUPS: [Group; 4] = [
    Group { title: "All goes well", scenarios: everyday::ALL },
    Group { title: "Trouble on board", scenarios: on_board::ALL },
    Group { title: "Trouble with the radio link", scenarios: radio::ALL },
    Group { title: "Trouble on the ground", scenarios: on_ground::ALL },
];

pub fn all() -> impl Iterator<Item = &'static Scenario> {
    GROUPS.iter().flat_map(|group| group.scenarios)
}

pub fn find(id: &str) -> Option<&'static Scenario> {
    all().find(|scenario| scenario.id == id)
}

const fn look(page: &'static str, text: &'static str) -> Look {
    Look { page, text }
}

/// A value moves to another one within about three times `tau` seconds, stays
/// there, and comes back.
const fn drift(param: Param, target: f64, tau: f64, seconds: f64) -> Step {
    Step::Play(Effect::Drift { param, target, tau, seconds })
}
