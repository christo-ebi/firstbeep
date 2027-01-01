use crate::format;

/// When a time-tagged command is to run.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum When {
    /// Seconds after it is sent.
    In(f64),
    /// UTC time of day, today.
    Clock(f64),
    /// UTC date and time.
    On(f64),
}

/// Shortest notice, in seconds. The command has to travel to the spacecraft and
/// be stored before it is due.
const NOTICE: f64 = 5.0;
const FARTHEST: f64 = 366.0 * 86_400.0;

impl When {
    /// `+10m`, `12:30:00` or `2026-12-31T12:30:00`.
    pub fn read(text: &str) -> Option<When> {
        if let Some(delay) = text.strip_prefix('+') {
            let (number, unit) = format::split_number(delay)?;
            let seconds = match unit.to_lowercase().as_str() {
                "s" | "" => 1.0,
                "m" | "min" => 60.0,
                "h" => 3600.0,
                "d" => 86_400.0,
                _ => return None,
            };
            return Some(When::In(number * seconds));
        }
        format::read_clock(text).map(When::Clock).or_else(|| format::read_stamp(text).map(When::On))
    }

    pub fn text(self) -> String {
        match self {
            When::In(s) if s >= 3600.0 && s % 3600.0 == 0.0 => format!("+{}h", s / 3600.0),
            When::In(s) if s >= 60.0 && s % 60.0 == 0.0 => format!("+{}m", s / 60.0),
            When::In(s) => format!("+{s}s"),
            When::Clock(s) => format::clock(s),
            When::On(t) => format::stamp(t),
        }
    }

    /// Exact release time, or why it cannot be used. A time of day that has
    /// passed is an error, not tomorrow: a late command must be deliberate.
    pub fn resolve(self, now: f64) -> Result<f64, String> {
        let release = match self {
            When::In(seconds) => (now + seconds).ceil(),
            When::On(t) => t,
            When::Clock(seconds) => {
                let today = (now / 86_400.0).floor() * 86_400.0 + seconds;
                if today < now {
                    let tomorrow = format::stamp(today + 86_400.0);
                    return Err(format!("{} UTC has passed. For tomorrow, write at={tomorrow}", format::clock(today)));
                }
                today
            }
        };
        if release < now {
            Err(format!("{} UTC has passed", format::stamp(release)))
        } else if release < now + NOTICE {
            Err(format!("Allow at least {NOTICE:.0} s, so it arrives before it is due"))
        } else if release > now + FARTHEST {
            Err("That is more than a year away".into())
        } else {
            Ok(release)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn release_times_are_never_guessed() {
        let now = 1_798_588_800.0 + 3600.0; // 01:00 UTC
        let at = |s: &str| When::read(s).unwrap().resolve(now);
        assert_eq!(at("01:10"), Ok(now + 600.0));
        assert_eq!(at("+90s"), Ok(now + 90.0));
        assert!(at("00:59").unwrap_err().contains("at=2026-12-31T00:59:00"));
        assert!(at("+2s").unwrap_err().contains("at least"));
        assert!(at("2020-01-01T00:00:00").unwrap_err().contains("passed"));
        assert!(at("2030-01-01T00:00:00").unwrap_err().contains("year"));
        assert_eq!((When::read("+"), When::read("+5x"), When::read("soon")), (None, None, None));
    }
}
