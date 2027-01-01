//! An eventful hour before the present, so that there is something to see at
//! once. It is made by the same code that runs live.

use firstbeep_core::language::{CommandRequest, parse};
use firstbeep_core::mission::demo::subsystems;

use super::effects::PROBLEMS;
use super::{Effect, Simulator};

pub const SECONDS: f64 = 3600.0;

/// Seconds before now, and what was sent. Includes a heater test, one to a subsystem
/// that is not there and one that is refused.
const COMMANDS: &[(f64, &str)] = &[
    (3300.0, "OBC.PING"),
    (2700.0, "COM.SET_TX_POWER power=27"),
    (2460.0, "ADC.SET_WHEEL_SPEED speed=1480"),
    (2300.0, "OBC.SET_MODE mode=SAFE"),
    (2240.0, "ADC.SET_WHEEL_SPEED speed=3000"),
    (2180.0, "OBC.SET_MODE mode=NOMINAL"),
    (1860.0, "PLD.SELF_TEST"),
    (1500.0, "COM.PING at=+2m"),
    (1320.0, "THM.PING ack=none"),
    (900.0, "COM.SET_TX_POWER power=27 at=+45m"),
    (780.0, "EPS.SET_HEATER state=ON"),
    (470.0, "EPS.SET_HEATER state=OFF"),
    (190.0, "OBC.PING"),
];

/// Seconds before now, and which problem.
const TROUBLE: &[(f64, usize)] =
    &[(3000.0, 1), (2050.0, 5), (1600.0, 0), (840.0, 0), (610.0, 3), (400.0, 2), (320.0, 4), (250.0, 1)];

/// When the radio link was down, and for how long.
const DROPOUT: (f64, f64) = (1250.0, 38.0);

/// A spacecraft at the start of the hour that ends at `end`, which knows what
/// will go wrong.
pub fn spacecraft(end: f64) -> Simulator {
    let mut simulator = Simulator::new(end - SECONDS);
    for (ago, problem) in TROUBLE {
        PROBLEMS.get(*problem).into_iter().for_each(|problem| simulator.plan(end - ago, problem.effect()));
    }
    simulator.plan(end - DROPOUT.0, Effect::Silence { subsystem: subsystems::COM, seconds: DROPOUT.1 });
    simulator
}

/// What was sent in that hour, and when. Oldest first.
pub fn commands(end: f64) -> impl Iterator<Item = (f64, CommandRequest)> {
    COMMANDS.iter().filter_map(move |(ago, line)| Some((end - ago, as_supported(line)?)))
}

/// The command, without options that the packet standard in use does not have.
fn as_supported(line: &str) -> Option<CommandRequest> {
    let plain = || line.split(" at=").next().and_then(|l| l.split(" ack=").next());
    parse(line).ok().or_else(|| parse(plain()?).ok())
}
