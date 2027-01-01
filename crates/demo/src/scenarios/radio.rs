//! The way between the spacecraft and the ground is bad.

use firstbeep_core::mission::demo::{params, subsystems};
use firstbeep_sim::Effect;

use super::{Scenario, Step, drift, look};

pub const ALL: &[Scenario] = &[
    Scenario {
        id: "damaged-packets",
        title: "Packets arrive damaged",
        about: "Every fifth packet has wrong bits. Their checksums give them away.",
        look: &[
            look("/packets", "Damaged packets are marked. Open one: FirstBeep even says which bits are wrong"),
            look("/subsystem/EPS?p=BUS_V", "Wrong values are never drawn. Marks at the foot show where they were"),
        ],
        steps: &[(0.0, Step::Play(Effect::BadLink { lost: 0.0, damaged: 0.2, seconds: 40.0 }))],
        seconds: 50.0,
    },
    Scenario {
        id: "lost-packets",
        title: "Packets get lost",
        about: "Every fifth packet never arrives. The numbers in the others reveal it.",
        look: &[
            look("/packets", "Gaps in the counting are listed as “missing”"),
            look("/traffic", "The bars get lower, although the spacecraft sends as before"),
        ],
        steps: &[(0.0, Step::Play(Effect::BadLink { lost: 0.2, damaged: 0.0, seconds: 40.0 }))],
        seconds: 50.0,
    },
    Scenario {
        id: "weak-signal",
        title: "Signal fades",
        about: "The signal gets too weak, and packets begin to suffer.",
        look: &[
            look("/subsystem/COM?p=RSSI", "The signal falls below its limit"),
            look("/packets", "Damage and losses begin a little later. One thing leads to another"),
        ],
        steps: &[
            (0.0, drift(params::RSSI, -117.0, 6.0, 45.0)),
            (12.0, Step::Play(Effect::BadLink { lost: 0.15, damaged: 0.15, seconds: 33.0 })),
        ],
        seconds: 65.0,
    },
    Scenario {
        id: "silence",
        title: "Everything goes silent",
        about: "For 25 seconds nothing arrives from any subsystem, as behind the Earth.",
        look: &[
            look("/", "All subsystems turn grey. Old values are never shown as if they were new"),
            look("/commands", "Send a command now, and see what becomes of it"),
        ],
        steps: &[
            (1.0, Step::Play(Effect::Silence { subsystem: subsystems::EPS, seconds: 25.0 })),
            (1.0, Step::Play(Effect::Silence { subsystem: subsystems::OBC, seconds: 25.0 })),
            (1.0, Step::Play(Effect::Silence { subsystem: subsystems::COM, seconds: 25.0 })),
            (1.0, Step::Play(Effect::Silence { subsystem: subsystems::ADC, seconds: 25.0 })),
            (1.0, Step::Play(Effect::Silence { subsystem: subsystems::THM, seconds: 25.0 })),
        ],
        seconds: 40.0,
    },
];
