//! Something is wrong with the spacecraft.

use firstbeep_core::mission::demo::{params, subsystems};
use firstbeep_sim::Effect;

use super::{Scenario, Step, drift, look};

pub const ALL: &[Scenario] = &[
    Scenario {
        id: "low-voltage",
        title: "Bus voltage drops",
        about: "The supply of all subsystems falls below its limit for half a minute.",
        look: &[
            look("/", "The voltage turns red, and shows up under “Out of limits”"),
            look("/subsystem/EPS?p=BUS_V", "The line crosses the yellow and then the red limit"),
            look("/events", "First a warning, then an alarm, then “Recovered”"),
        ],
        steps: &[(0.0, drift(params::BUS_V, 21.2, 4.0, 35.0))],
        seconds: 55.0,
    },
    Scenario {
        id: "hot-computer",
        title: "Computer board overheats",
        about: "The temperature climbs for two minutes. There is time to react.",
        look: &[
            look("/subsystem/THM?p=OBC_T", "A slow climb: the warning comes long before the alarm"),
            look("/commands", "Lighten the load: switch the computer to SAFE"),
        ],
        steps: &[(0.0, drift(params::OBC_T, 74.0, 25.0, 110.0))],
        seconds: 150.0,
    },
    Scenario {
        id: "battery-drain",
        title: "Battery runs empty",
        about: "Something draws power that should not. The charge falls below its limit.",
        look: &[
            look(
                "/compare?p=EPS.BUS_I,EPS.BAT_SOC,EPS.BUS_V",
                "The current is too high, and charge and voltage follow",
            ),
            look("/events", "The current was the first sign"),
        ],
        steps: &[
            (0.0, drift(params::BUS_I, 4.6, 2.0, 80.0)),
            (2.0, drift(params::BAT_SOC, 14.0, 26.0, 80.0)),
            (10.0, drift(params::BUS_V, 23.2, 25.0, 70.0)),
        ],
        seconds: 110.0,
    },
    Scenario {
        id: "heater-stuck",
        title: "Heater cannot be switched off",
        about: "The switch says OFF, but the current stays high and the battery gets too warm.",
        look: &[
            look("/subsystem/EPS?p=BUS_I", "The command is completed, and yet the current does not fall"),
            look("/subsystem/EPS?p=BAT_TEMP", "“Completed” is not proof. The temperature tells the truth"),
        ],
        steps: &[
            (2.0, Step::Send("EPS.SET_HEATER state=ON")),
            (6.0, drift(params::BUS_I, 2.2, 1.0, 80.0)),
            (6.0, drift(params::BAT_TEMP, 47.0, 25.0, 80.0)),
            (15.0, Step::Send("EPS.SET_HEATER state=OFF")),
            (30.0, Step::Send("EPS.SET_HEATER state=OFF")),
        ],
        seconds: 110.0,
    },
    Scenario {
        id: "tumbling",
        title: "Spacecraft starts to tumble",
        about: "It turns around all three axes, and loses the sun.",
        look: &[
            look("/compare?p=ADC.RATE_X,ADC.RATE_Y,ADC.RATE_Z,ADC.SUN_ERR", "All rates leave their limits at once"),
            look("/commands", "Switch the control mode to DETUMBLE"),
        ],
        steps: &[
            (0.0, drift(params::RATE_X, 2.6, 5.0, 45.0)),
            (0.0, drift(params::RATE_Y, -2.3, 6.0, 45.0)),
            (0.0, drift(params::RATE_Z, 1.6, 4.0, 45.0)),
            (2.0, drift(params::SUN_ERR, 48.0, 10.0, 45.0)),
            (25.0, Step::Send("ADC.SET_MODE mode=DETUMBLE")),
            (55.0, Step::Send("ADC.SET_MODE mode=SUN_POINT")),
        ],
        seconds: 85.0,
    },
    Scenario {
        id: "fast-wheel",
        title: "Wheel spins too fast",
        about: "The reaction wheel runs away, past the speed it is built for.",
        look: &[
            look("/subsystem/ADC?p=WHEEL", "The speed passes 5,000 and then 6,000 rpm"),
            look("/commands", "Set the wheel to a lower speed"),
        ],
        steps: &[(0.0, drift(params::WHEEL, 6700.0, 9.0, 50.0))],
        seconds: 75.0,
    },
    Scenario {
        id: "busy-processor",
        title: "Processor overloads",
        about: "A task does not end. The load goes to 100 %, and the memory fills up.",
        look: &[
            look("/compare?p=OBC.CPU,OBC.RAM", "The load jumps, and the memory grows steadily"),
            look("/commands", "A restart of the computer helps"),
        ],
        steps: &[
            (0.0, drift(params::CPU, 104.0, 3.0, 55.0)),
            (5.0, drift(params::RAM, 97.0, 14.0, 50.0)),
            (60.0, Step::Send("OBC.REBOOT")),
        ],
        seconds: 85.0,
    },
    Scenario {
        id: "restarts",
        title: "Computer restarts again and again",
        about: "It comes back, runs for some seconds, and is gone again. Three times.",
        look: &[
            look("/events", "“Telemetry stopped” and “is back” take turns"),
            look("/subsystem/OBC?p=CPU", "Gaps in the line, where nothing arrived"),
        ],
        steps: &[
            (1.0, Step::Play(Effect::Silence { subsystem: subsystems::OBC, seconds: 12.0 })),
            (25.0, Step::Play(Effect::Silence { subsystem: subsystems::OBC, seconds: 12.0 })),
            (49.0, Step::Play(Effect::Silence { subsystem: subsystems::OBC, seconds: 12.0 })),
        ],
        seconds: 75.0,
    },
    Scenario {
        id: "frozen-sensor",
        title: "Sensor is frozen",
        about: "The voltage stays exactly the same. It looks perfect, and that is the problem.",
        look: &[
            look("/subsystem/EPS?p=BUS_V", "A real value always moves a little. This line is flat"),
            look("/subsystem/EPS?p=BUS_I", "Its neighbour goes on moving"),
        ],
        steps: &[
            (0.0, Step::Play(Effect::Freeze { param: params::BUS_V, seconds: 60.0 })),
            (15.0, Step::Send("EPS.SET_HEATER state=ON")),
            (40.0, Step::Send("EPS.SET_HEATER state=OFF")),
        ],
        seconds: 65.0,
    },
    Scenario {
        id: "no-answer",
        title: "A subsystem does not answer",
        about: "The camera is not connected, so a command to it gets no answer at all.",
        look: &[
            look("/commands", "“No answer” is a result of its own. It is neither done nor refused"),
            look("/", "The camera is marked as not connected"),
        ],
        steps: &[(2.0, Step::Send("PLD.SELF_TEST"))],
        seconds: 25.0,
    },
];
