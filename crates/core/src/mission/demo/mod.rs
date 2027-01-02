//! The demonstration spacecraft. Everything about it is made up. It is defined
//! in the folder `missions/demo`, which is built into the program.
//!
//! The simulator and the tests call its parts by name: `params::BUS_V`.

use firstbeep_proto::Standard;

use super::Mission;

/// The mission file and the procedures.
const FILE: &str = concat!(
    include_str!("../../../../../missions/demo/mission.kdl"),
    include_str!("../../../../../missions/demo/tests/procedures.kdl")
);

/// The demonstration. A mistake in its file is found by the tests below. Should
/// one get past them, the program starts with an empty mission.
pub(super) fn load() -> &'static Mission {
    super::file::load(FILE).unwrap_or_else(|_| {
        Box::leak(Box::new(Mission {
            name: "The demonstration could not be read",
            about: "",
            standard: Standard::Pus,
            packets: Standard::Pus.packets(),
            subsystems: vec![],
            apps: vec![],
            params: vec![],
            reports: vec![],
            commands: vec![],
            events: vec![],
            events_by_param: false,
            scheduler: None,
            procedures: vec![],
            link: None,
            failures: vec![],
            report_index: Default::default(),
        }))
    })
}

/// Names for the entries of the file, in its order. A test checks that each
/// name stands for the right entry.
macro_rules! names {
    ($module:ident: $handle:ident $($name:ident = $path:literal,)*) => {
        pub mod $module {
            use crate::mission::$handle;

            #[allow(non_camel_case_types, clippy::upper_case_acronyms, reason = "named after the entries")]
            #[repr(u16)]
            enum Position { $($name),* }

            $(pub const $name: $handle = $handle::at(Position::$name as u16);)*

            #[cfg(test)]
            pub const ALL: &[($handle, &str)] = &[$(($name, $path)),*];
        }
    };
}

names! { subsystems: Subsystem
    EPS = "EPS",
    OBC = "OBC",
    COM = "COM",
    ADC = "ADC",
    THM = "THM",
    PLD = "PLD",
}

names! { apps: App
    PCU = "EPS.PCU",
    BAT = "EPS.BAT",
    CORE = "OBC.CORE",
    DATA = "OBC.DATA",
    TRX = "COM.TRX",
    CTL = "ADC.CTL",
    SNS = "ADC.SNS",
    HUB = "THM.HUB",
    CAM = "PLD.CAM",
    IPU = "PLD.IPU",
}

names! { params: Param
    BUS_V = "EPS.BUS_V",
    BUS_I = "EPS.BUS_I",
    V5 = "EPS.V5",
    V3V3 = "EPS.V3V3",
    HEATER = "EPS.HEATER",
    PLD_RAIL = "EPS.PLD_RAIL",
    POWER = "EPS.POWER",
    BAT_TEMP = "EPS.BAT_TEMP",
    BAT_SOC = "EPS.BAT_SOC",
    CPU = "OBC.CPU",
    CORE_T = "OBC.CORE_T",
    CLK_DRIFT = "OBC.CLK_DRIFT",
    MODE = "OBC.MODE",
    SCHED_N = "OBC.SCHED_N",
    RAM = "OBC.RAM",
    STORE = "OBC.STORE",
    RSSI = "COM.RSSI",
    TX_PWR = "COM.TX_PWR",
    PA_T = "COM.PA_T",
    LOCK = "COM.LOCK",
    TX = "COM.TX",
    WHEEL = "ADC.WHEEL",
    SUN_ERR = "ADC.SUN_ERR",
    ADCS_MODE = "ADC.ADCS_MODE",
    RATE_X = "ADC.RATE_X",
    RATE_Y = "ADC.RATE_Y",
    RATE_Z = "ADC.RATE_Z",
    OBC_T = "THM.OBC_T",
    PANEL_T = "THM.PANEL_T",
    TANK_T = "THM.TANK_T",
    RF_T = "THM.RF_T",
    SENS_T = "PLD.SENS_T",
    SHUTTER = "PLD.SHUTTER",
    FRAMES = "PLD.FRAMES",
}

names! { commands: Command
    SET_HEATER = "EPS.PCU.SET_HEATER",
    SET_PAYLOAD_RAIL = "EPS.PCU.SET_PAYLOAD_RAIL",
    SET_HK_PERIOD = "EPS.PCU.SET_HK_PERIOD",
    PING_PCU = "EPS.PCU.PING",
    PING_BAT = "EPS.BAT.PING",
    PING_CORE = "OBC.CORE.PING",
    SET_MODE = "OBC.CORE.SET_MODE",
    REBOOT = "OBC.CORE.REBOOT",
    ENABLE_SCHEDULE = "OBC.CORE.ENABLE_SCHEDULE",
    DISABLE_SCHEDULE = "OBC.CORE.DISABLE_SCHEDULE",
    RESET_SCHEDULE = "OBC.CORE.RESET_SCHEDULE",
    DELETE_SCHEDULED = "OBC.CORE.DELETE_SCHEDULED",
    REPORT_SCHEDULE = "OBC.CORE.REPORT_SCHEDULE",
    PING_DATA = "OBC.DATA.PING",
    SET_TX = "COM.TRX.SET_TX",
    SET_TX_POWER = "COM.TRX.SET_TX_POWER",
    PING_TRX = "COM.TRX.PING",
    SET_ADCS_MODE = "ADC.CTL.SET_MODE",
    SET_WHEEL_SPEED = "ADC.CTL.SET_WHEEL_SPEED",
    PING_CTL = "ADC.CTL.PING",
    PING_SNS = "ADC.SNS.PING",
    PING_HUB = "THM.HUB.PING",
    SELF_TEST = "PLD.CAM.SELF_TEST",
    PING_IPU = "PLD.IPU.PING",
}

names! { reports: Report
    PCU_1 = "EPS.PCU report 1",
    PCU_2 = "EPS.PCU report 2",
    PCU_3 = "EPS.PCU report 3",
    BAT_1 = "EPS.BAT report 1",
    BAT_2 = "EPS.BAT report 2",
    CORE_1 = "OBC.CORE report 1",
    CORE_2 = "OBC.CORE report 2",
    CORE_3 = "OBC.CORE report 3",
    DATA_1 = "OBC.DATA report 1",
    DATA_2 = "OBC.DATA report 2",
    DATA_3 = "OBC.DATA report 3",
    TRX_1 = "COM.TRX report 1",
    TRX_2 = "COM.TRX report 2",
    TRX_3 = "COM.TRX report 3",
    CTL_1 = "ADC.CTL report 1",
    CTL_2 = "ADC.CTL report 2",
    SNS_1 = "ADC.SNS report 1",
    SNS_2 = "ADC.SNS report 2",
    SNS_3 = "ADC.SNS report 3",
    HUB_1 = "THM.HUB report 1",
    HUB_2 = "THM.HUB report 2",
    HUB_3 = "THM.HUB report 3",
    CAM_1 = "PLD.CAM report 1",
    CAM_2 = "PLD.CAM report 2",
    IPU_1 = "PLD.IPU report 1",
    IPU_2 = "PLD.IPU report 2",
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mission::{App, Command, Param, Report, Subsystem};

    #[test]
    fn the_file_has_no_mistake() {
        let problems = super::super::file::load(FILE).err().unwrap_or_default();
        assert!(problems.is_empty(), "{}", problems.iter().map(|p| format!("{p}\n")).collect::<String>());
    }

    #[test]
    fn names_stand_for_the_right_entries() {
        assert!(
            subsystems::ALL
                .iter()
                .map(|(subsystem, name)| (*subsystem, *name))
                .eq(Subsystem::all().map(|u| (u, u.key)))
        );
        assert_eq!(apps::ALL.len(), App::all().count());
        assert!(apps::ALL.iter().all(|(app, name)| format!("{app:?}") == *name));
        assert_eq!(params::ALL.len(), Param::all().count());
        assert!(params::ALL.iter().all(|(param, name)| param.path() == *name));
        assert_eq!(reports::ALL.len(), Report::all().count());
        assert!(reports::ALL.iter().all(|(report, name)| format!("{report:?}") == *name));
        assert_eq!(commands::ALL.len(), Command::all().count());
        assert!(commands::ALL.iter().all(|(command, name)| command.full_path() == *name));
    }
}
