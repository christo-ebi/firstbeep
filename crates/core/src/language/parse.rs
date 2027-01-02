use firstbeep_proto::Ack;

use super::{CommandRequest, When, read_ack};
use crate::mission::{Command, capabilities, packets};

/// Reads a command line: `EPS.SET_HEATER state=ON ack=none at=+10m`. The error
/// says what to change.
pub fn parse(text: &str) -> Result<CommandRequest, String> {
    let mut words = text.split_whitespace();
    let path = words.next().ok_or("Type a command")?;
    let command = Command::by_path(path).ok_or_else(|| format!("No command called {path}"))?;
    let mut values: Vec<(&str, Option<String>)> = command.args.iter().map(|a| (a.name, None)).collect();
    let (mut ack, mut at) = (None, None);
    for word in words {
        let (name, value) = word.split_once('=').ok_or_else(|| format!("Write {word} as name=value"))?;
        let twice = match name.to_ascii_lowercase().as_str() {
            "ack" => ack.replace(ack_option(value)?).is_some(),
            "at" => at.replace(time_option(value, command)?).is_some(),
            _ => {
                let given = command.args.iter().zip(&mut values).find(|(a, _)| a.name.eq_ignore_ascii_case(name));
                let (arg, slot) = given.ok_or_else(|| format!("{} has no argument called {name}", command.path()))?;
                slot.1.replace(arg.check(value)?).is_some()
            }
        };
        if twice {
            return Err(format!("{name} is given twice"));
        }
    }
    let missing: Vec<&str> = values.iter().filter(|(_, v)| v.is_none()).map(|(name, _)| *name).collect();
    if !missing.is_empty() {
        return Err(format!("Still needs {}", missing.join(" and ")));
    }
    let args = values.into_iter().filter_map(|(_, value)| value).collect();
    Ok(CommandRequest { command, args, ack: ack.unwrap_or(Ack::ALL), at })
}

fn ack_option(value: &str) -> Result<Ack, String> {
    if !packets().capabilities().choose_reports {
        return Err("The packet standard in use always sends the same reports".into());
    }
    read_ack(value).ok_or_else(|| "ack is all, none, or a list of accept, start, progress and complete".into())
}

fn time_option(value: &str, command: Command) -> Result<When, String> {
    if !capabilities().schedule {
        return Err(match packets().capabilities().schedule {
            true => "No app of this mission keeps time-tagged commands. One that does needs scheduler=#true",
            false => "The packet standard in use has no time-tagged commands",
        }
        .into());
    }
    if command.manages_schedule() {
        return Err("Schedule commands cannot be time-tagged themselves".into());
    }
    When::read(value).ok_or_else(|| "Give the time as at=+10m, at=12:30:00 or at=2026-12-31T12:30:00".into())
}

#[cfg(test)]
mod tests {
    use firstbeep_proto::Standard;

    use super::*;
    use crate::mission::use_standard;

    #[test]
    fn requests_read_back_from_their_text() {
        for text in [
            "OBC.PING",
            "EPS.SET_HEATER state=ON ack=none at=+10m",
            "OBC.PING ack=accept,complete",
            "OBC.PING at=12:30:00",
            "OBC.PING at=2026-12-31T12:30:00",
        ] {
            assert_eq!(parse(text).unwrap().text(), text);
        }
        assert_eq!(parse("eps.set_heater STATE=on").unwrap().text(), "EPS.SET_HEATER state=ON");
        assert_eq!(parse("OBC.PING ack=all").unwrap().text(), "OBC.PING");
    }

    #[test]
    fn mistakes_are_explained() {
        for (text, reason) in [
            ("", "Type a command"),
            ("NOPE.X", "No command"),
            ("EPS.SET_HEATER", "Still needs state"),
            ("EPS.SET_HEATER ON", "name=value"),
            ("EPS.SET_HEATER state=MAYBE", "OFF or ON"),
            ("EPS.SET_HEATER state=ON state=OFF", "twice"),
            ("EPS.SET_HEATER state=ON colour=red", "no argument"),
            ("COM.SET_TX_POWER power=99", "between 10 and 33"),
            ("COM.SET_TX_POWER power=NaN", "between"),
            ("OBC.PING ack=maybe", "ack is"),
            ("OBC.PING ack=", "ack is"),
            ("OBC.PING at=soon", "Give the time"),
            ("OBC.PING at=+5m at=+6m", "twice"),
            ("OBC.RESET_SCHEDULE at=+5m", "cannot be"),
        ] {
            assert!(parse(text).unwrap_err().contains(reason), "{text}");
        }
    }

    #[test]
    fn options_exist_only_where_the_standard_has_them() {
        use_standard(Standard::Cfs);
        assert!(parse("OBC.PING ack=none").is_err() && parse("OBC.PING at=+5m").is_err());
        assert!(parse("OBC.RESET_SCHEDULE").is_err() && parse("OBC.PING").is_ok());
    }
}
