//! The trouble is on our side: the network, the recorder, or the colleagues.

use super::{Scenario, Step, Trouble, look};

pub const ALL: &[Scenario] = &[
    Scenario {
        id: "colleague",
        title: "A colleague asks for control",
        about: "Ben opens FirstBeep on his phone. Only one of you can command at a time.",
        look: &[
            look("/", "Press “Hand over” at the top. Ben sends some commands and gives control back"),
            look("/commands", "While Ben has control, your buttons are grey. His name is next to his commands"),
        ],
        steps: &[(1.0, Step::Ground(Trouble::BenAsks))],
        seconds: 60.0,
    },
    Scenario {
        id: "slow-network",
        title: "The network is slow",
        about: "Every message takes two seconds longer, as on a weak mobile connection.",
        look: &[
            look("/", "The top of the page says so, and how late the values are"),
            look("/commands", "Commands still work, only later"),
        ],
        steps: &[(0.0, Step::Ground(Trouble::SlowNetwork { delay: 2.0, seconds: 35.0 }))],
        seconds: 45.0,
    },
    Scenario {
        id: "too-late",
        title: "Values are too old to act on",
        about: "The network is so slow that you would decide on old values.",
        look: &[
            look("/", "From 5 seconds on, the page turns grey and nothing can be sent"),
            look("/commands", "Try to send a command: it is refused, and you are told why"),
        ],
        steps: &[(0.0, Step::Ground(Trouble::SlowNetwork { delay: 7.0, seconds: 30.0 }))],
        seconds: 45.0,
    },
    Scenario {
        id: "no-connection",
        title: "The connection breaks",
        about: "For 15 seconds the server cannot be reached. It goes on recording.",
        look: &[
            look("/", "A red line says since when nothing is live"),
            look("/telemetry", "Afterwards nothing is missing: what was recorded meanwhile is loaded"),
        ],
        steps: &[(1.0, Step::Ground(Trouble::NoConnection { seconds: 15.0 }))],
        seconds: 30.0,
    },
    Scenario {
        id: "full-disk",
        title: "The disk is full",
        about: "Telemetry still arrives, but it cannot be stored any more.",
        look: &[
            look("/recordings", "NOT RECORDING, on every page, so that nobody misses it"),
            look("/", "Values stay live, and commands still work"),
        ],
        steps: &[(1.0, Step::Ground(Trouble::FullDisk { seconds: 25.0 }))],
        seconds: 32.0,
    },
    Scenario {
        id: "no-recorder",
        title: "The recorder stops",
        about: "The program that listens to the spacecraft is gone for 15 seconds.",
        look: &[
            look("/interfaces", "Nothing is listened on, so nothing arrives"),
            look("/", "Nothing can be sent either, because every command is recorded first"),
        ],
        steps: &[(1.0, Step::Ground(Trouble::NoRecorder { seconds: 15.0 }))],
        seconds: 28.0,
    },
    Scenario {
        id: "strangers",
        title: "Someone else sends data",
        about: "Datagrams come from an address that is not the spacecraft's.",
        look: &[
            look("/interfaces", "They are ignored and counted: “Ignored, other addresses”"),
            look("/telemetry", "No value has changed because of them"),
        ],
        steps: &[
            (2.0, Step::Ground(Trouble::Strangers { count: 3 })),
            (8.0, Step::Ground(Trouble::Strangers { count: 5 })),
            (14.0, Step::Ground(Trouble::Strangers { count: 4 })),
        ],
        seconds: 20.0,
    },
];
