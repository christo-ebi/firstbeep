//! Parameters: the values in telemetry.

use super::{App, Encoding, Formula, handle};

/// Marks a limit that is not set.
pub const NOT_SET: f64 = f64::NAN;

/// Health of a value. The order is by severity, so the worst of several is
/// their maximum.
#[derive(Clone, Copy, PartialEq, Eq, Debug, PartialOrd, Ord)]
pub enum Health {
    Nominal,
    /// Nothing received lately, so nothing is known.
    Stale,
    Warning,
    Alarm,
}

impl Health {
    pub fn label(self) -> &'static str {
        match self {
            Health::Nominal => "Nominal",
            Health::Stale => "Stale",
            Health::Warning => "Warning",
            Health::Alarm => "Alarm",
        }
    }
}

pub struct ParamDef {
    pub app: App,
    pub id: &'static str,
    pub name: &'static str,
    /// Engineering unit, such as `V`. Empty if it has none.
    pub eng: &'static str,
    pub decimals: usize,
    /// How it stands in a report. Without a meaning for a value that is worked out.
    pub encoding: Encoding,
    /// How it is worked out from others, if it is not in any report.
    pub formula: Option<Formula>,
    /// Low alarm, low warning, high warning, high alarm.
    pub limits: [f64; 4],
    /// Names of its states, for a parameter that is not a number.
    pub states: &'static [&'static str],
    /// The number of each state in the packet, where it is not its position.
    pub state_numbers: &'static [i64],
    /// Usual value, slow swing, noise, and seconds to follow a change. The
    /// simulator uses them, and charts choose their smallest range from them.
    pub usual: f64,
    pub swing: f64,
    pub noise: f64,
    pub tau: f64,
}

handle! {
    Param for ParamDef in params
}

impl Param {
    /// `EPS.BUS_V`. IDs are unique within a subsystem.
    pub fn path(self) -> String {
        format!("{}.{}", self.app.subsystem.key, self.id)
    }

    /// Finds `SUBSYSTEM.ID` or `SUBSYSTEM.APP.ID`.
    pub fn by_path(path: &str) -> Option<Param> {
        let (subsystem, rest) = path.split_once('.')?;
        let (app, id) = rest.split_once('.').map_or((None, rest), |(app, id)| (Some(app), id));
        Param::all().find(|p| {
            p.app.subsystem.key.eq_ignore_ascii_case(subsystem)
                && p.id.eq_ignore_ascii_case(id)
                && app.is_none_or(|a| p.app.key.eq_ignore_ascii_case(a))
        })
    }

    /// Text that searches look through.
    pub fn search_text(self) -> String {
        let (app, subsystem) = (self.app, self.app.subsystem);
        format!(
            "{} {}.{}.{} {} {} {} 0x{:x}",
            self.path(),
            subsystem.key,
            app.key,
            self.id,
            self.name,
            subsystem.name,
            app.name,
            app.apid
        )
    }

    /// The value for a number from a packet. That of a state is its position in
    /// `states`, whatever its number is.
    pub fn from_packet(self, number: f64) -> f64 {
        if self.state_numbers.is_empty() {
            return number;
        }
        let position = self.state_numbers.iter().position(|n| *n as f64 == number);
        position.unwrap_or(self.state_numbers.len()) as f64
    }

    /// The number that stands for a value in a packet.
    pub fn to_packet(self, value: f64) -> f64 {
        if self.state_numbers.is_empty() {
            return value;
        }
        self.state_numbers.get(value.round() as usize).map_or(value, |n| *n as f64)
    }

    pub fn is_number(self) -> bool {
        self.states.is_empty()
    }

    pub fn health_of(self, value: f64) -> Health {
        let [low_alarm, low_warning, high_warning, high_alarm] = self.limits;
        if value.is_nan() {
            Health::Stale
        } else if value < low_alarm || value > high_alarm {
            Health::Alarm
        } else if value < low_warning || value > high_warning {
            Health::Warning
        } else {
            Health::Nominal
        }
    }

    /// The value without its engineering unit.
    pub fn number(self, value: f64) -> String {
        if value.is_nan() {
            return "—".into();
        }
        if !self.is_number() {
            return self.states.get(value.round() as usize).copied().unwrap_or("?").into();
        }
        let text = format!("{:.*}", self.decimals, value);
        match text.strip_prefix('-') {
            // Avoids "-0.00".
            Some(digits) if digits.chars().all(|c| c == '0' || c == '.') => digits.into(),
            Some(digits) => format!("−{digits}"),
            None => text,
        }
    }

    /// The value as it is shown to people.
    pub fn text(self, value: f64) -> String {
        if value.is_nan() || self.eng.is_empty() {
            self.number(value)
        } else {
            format!("{} {}", self.number(value), self.eng)
        }
    }

    /// Position inside the warning band: 0 is centred, 1 is at a warning limit.
    pub fn closeness(self, value: f64) -> Option<f64> {
        let [_, low, high, _] = self.limits;
        if value.is_nan() || high.is_nan() {
            return None;
        }
        // With only a high limit, measure from zero.
        let low = if low.is_nan() { -high } else { low };
        Some(((value - (low + high) / 2.0) / ((high - low) / 2.0)).abs())
    }
}

impl std::fmt::Debug for Param {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str(&self.path())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mission::demo::params::{CPU, MODE, WHEEL};

    #[test]
    fn closeness_covers_one_sided_limits() {
        assert_eq!((CPU.closeness(40.0), MODE.closeness(1.0)), (Some(0.5), None));
        for param in Param::all().filter(|p| !p.limits[2].is_nan()) {
            assert!((param.closeness(param.limits[2]).unwrap() - 1.0).abs() < 1e-9, "{param:?}");
        }
    }

    #[test]
    fn values_read_well() {
        assert_eq!((WHEEL.text(-0.2), WHEEL.text(-12.0)), ("0 rpm".into(), "−12 rpm".into()));
        assert_eq!((MODE.text(0.0), MODE.text(9.0), CPU.text(f64::NAN)), ("SAFE".into(), "?".into(), "—".into()));
    }

    #[test]
    fn paths_may_name_the_app() {
        assert_eq!(Param::by_path("eps.bat.bat_temp"), Param::by_path("EPS.BAT_TEMP"));
        assert_eq!(Param::by_path("EPS.PCU.BAT_TEMP"), None);
    }
}
