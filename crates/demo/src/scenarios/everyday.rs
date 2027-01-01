//! All goes well.

use firstbeep_core::mission::demo::params;

use super::{Scenario, Step, drift, look};

pub const ALL: &[Scenario] = &[
    Scenario {
        id: "first-command",
        title: "Send the first command",
        about: "A connection test goes to the computer, and its answer comes back.",
        look: &[
            look("/commands", "The command passes its stages: accepted, started, completed"),
            look("/packets", "The packet that went out, and the answers, byte by byte"),
        ],
        steps: &[(2.0, Step::Send("OBC.PING")), (8.0, Step::Send("EPS.PING")), (14.0, Step::Send("COM.PING"))],
        seconds: 22.0,
    },
    Scenario {
        id: "heater",
        title: "Warm the battery",
        about: "The battery heater is switched on for a minute. The bus has to carry it.",
        look: &[
            look("/subsystem/EPS?p=BUS_I", "The current rises by about 0.9 A, right after the command on the chart"),
            look("/subsystem/EPS?p=BAT_TEMP", "The battery slowly gets warmer"),
        ],
        steps: &[(3.0, Step::Send("EPS.SET_HEATER state=ON")), (63.0, Step::Send("EPS.SET_HEATER state=OFF"))],
        seconds: 75.0,
    },
    Scenario {
        id: "ground-pass",
        title: "Fly over the ground station",
        about: "The signal grows while the spacecraft comes closer, and gets weaker when it leaves.",
        look: &[
            look("/subsystem/COM?p=RSSI", "The received signal rises and falls in a smooth curve"),
            look("/traffic", "The transmitter has more power, so more data would fit"),
        ],
        steps: &[
            (0.0, drift(params::RSSI, -98.0, 4.0, 12.0)),
            (12.0, Step::Send("COM.SET_TX_POWER power=30")),
            (12.0, drift(params::RSSI, -58.0, 9.0, 35.0)),
            (47.0, drift(params::RSSI, -97.0, 9.0, 25.0)),
            (70.0, Step::Send("COM.SET_TX_POWER power=27")),
        ],
        seconds: 80.0,
    },
    Scenario {
        id: "eclipse",
        title: "Fly through the night",
        about: "The Earth covers the sun for a minute. The battery takes over, and the panels get cold.",
        look: &[
            look(
                "/compare?p=EPS.BUS_V,EPS.BAT_SOC,THM.PANEL_T",
                "Voltage, charge and panel temperature go down together",
            ),
            look("/", "Nothing leaves its limits. This is how it should be"),
        ],
        steps: &[
            (3.0, drift(params::BUS_V, 26.4, 8.0, 60.0)),
            (3.0, drift(params::BAT_SOC, 62.0, 40.0, 60.0)),
            (3.0, drift(params::PANEL_T, -18.0, 25.0, 60.0)),
        ],
        seconds: 90.0,
    },
    Scenario {
        id: "turn",
        title: "Turn the spacecraft",
        about: "The reaction wheel speeds up, and the spacecraft turns the other way.",
        look: &[
            look(
                "/compare?p=ADC.WHEEL,ADC.RATE_X,ADC.SUN_ERR",
                "The wheel, the turning rate and the pointing error belong together",
            ),
            look("/commands", "Two commands did this"),
        ],
        steps: &[
            (3.0, Step::Send("ADC.SET_WHEEL_SPEED speed=3200")),
            (4.0, drift(params::RATE_X, 0.6, 3.0, 14.0)),
            (4.0, drift(params::SUN_ERR, 4.2, 6.0, 18.0)),
            (40.0, Step::Send("ADC.SET_WHEEL_SPEED speed=1480")),
            (41.0, drift(params::RATE_X, -0.6, 3.0, 14.0)),
        ],
        seconds: 65.0,
    },
    Scenario {
        id: "safe-mode-drill",
        title: "Practise safe mode",
        about: "The computer goes to its safest mode and back. Some commands are refused meanwhile.",
        look: &[
            look("/commands", "The wheel command is refused, and the reason is given. That is correct"),
            look("/subsystem/OBC", "The software mode says SAFE, and later NOMINAL again"),
        ],
        steps: &[
            (3.0, Step::Send("OBC.SET_MODE mode=SAFE")),
            (12.0, Step::Send("ADC.SET_WHEEL_SPEED speed=3000")),
            (30.0, Step::Send("OBC.SET_MODE mode=NOMINAL")),
        ],
        seconds: 40.0,
    },
    Scenario {
        id: "timeline",
        title: "Plan commands for later",
        about: "Three commands go up now, and the spacecraft carries them out by itself at their times.",
        look: &[
            look("/commands", "The on-board schedule counts down, and each command starts on time"),
            look("/subsystem/OBC?p=SCHED_N", "The number of waiting commands goes up by three, then down"),
        ],
        steps: &[
            (2.0, Step::Send("EPS.PING at=+20s")),
            (3.0, Step::Send("THM.PING at=+30s")),
            (4.0, Step::Send("ADC.PING at=+40s")),
        ],
        seconds: 55.0,
    },
    Scenario {
        id: "restart",
        title: "Restart the computer",
        about: "The computer is silent for 12 seconds, and then starts again. Everything else goes on.",
        look: &[
            look("/subsystem/OBC", "The values turn grey, because nothing new arrives, and then come back"),
            look("/events", "An event says when telemetry is back"),
        ],
        steps: &[(3.0, Step::Send("OBC.REBOOT"))],
        seconds: 30.0,
    },
];
