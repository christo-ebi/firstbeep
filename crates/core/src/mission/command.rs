//! Commands: what the spacecraft can be told to do.

use super::{App, Encoding, Param, capabilities, handle, packets};

/// What a command does, whatever the packet standard.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Operation {
    /// The app only answers.
    ConnectionTest,
    /// A numbered function of the app.
    Function(u32),
    /// PUS: any other request, by service and subtype.
    Request { service: u8, subtype: u8 },
    /// Changes how often a report is sent.
    ReportPeriod,
    /// Manages the on-board schedule.
    Schedule(ScheduleOperation),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ScheduleOperation {
    Enable,
    Disable,
    Reset,
    Delete,
    Report,
}

#[derive(Clone, Copy)]
pub enum ArgKind {
    /// One of several words. `numbers` has the number of each in the packet,
    /// where that is not its position.
    Choice { options: &'static [&'static str], numbers: &'static [i64] },
    /// A number that may have a fraction.
    Number { low: f64, high: f64, eng: &'static str },
    /// A whole number.
    Whole { low: i128, high: i128 },
    /// Characters. Filled up with zeros to so many bytes, or with their length in
    /// front and at most so many.
    Text { bytes: u16, is_sized: bool },
}

pub struct ArgDef {
    pub name: &'static str,
    pub kind: ArgKind,
    /// How it stands in the packet. Not used for text.
    pub encoding: Encoding,
    pub default: &'static str,
    pub help: &'static str,
}

impl ArgDef {
    /// The value in its normal form, or what is wrong with it.
    pub fn check(&self, value: &str) -> Result<String, String> {
        match self.kind {
            ArgKind::Choice { options, .. } => options
                .iter()
                .find(|o| o.eq_ignore_ascii_case(value))
                .map(|o| o.to_string())
                .ok_or_else(|| format!("{} must be {}", self.name, options.join(" or "))),
            ArgKind::Number { low, high, eng } => match value.parse::<f64>() {
                Ok(n) if (low..=high).contains(&n) => Ok(value.to_string()),
                _ => Err(format!("{} must be between {low} and {high} {eng}", self.name).trim_end().to_string()),
            },
            ArgKind::Whole { low, high } => {
                let hex = value.strip_prefix("0x").or(value.strip_prefix("0X"));
                let number = hex.map_or_else(|| value.parse().ok(), |h| i128::from_str_radix(h, 16).ok());
                number
                    .filter(|n| (low..=high).contains(n))
                    .map(|n| n.to_string())
                    .ok_or_else(|| format!("{} must be a whole number from {low} to {high}", self.name))
            }
            ArgKind::Text { bytes, is_sized } => {
                // Without a length, one zero always ends the text.
                let most = usize::from(if is_sized { bytes } else { bytes.saturating_sub(1) });
                if value.len() <= most {
                    Ok(value.to_string())
                } else {
                    Err(format!("{} may have {most} characters", self.name))
                }
            }
        }
    }
}

pub struct CommandDef {
    pub app: App,
    pub name: &'static str,
    pub title: &'static str,
    pub help: &'static str,
    pub operation: Operation,
    /// cFS: its function code. F´: its opcode. None where the mission follows the
    /// rule of the demonstration.
    pub code: Option<u32>,
    pub args: &'static [ArgDef],
    /// Needs a press and hold before it is sent.
    pub critical: bool,
    /// Parameter to look at afterwards.
    pub shows: Param,
}

handle! {
    Command for CommandDef in commands
}

impl Command {
    /// Commands that exist in the packet standard in use.
    pub fn offered() -> impl Iterator<Item = Command> {
        let scheduling = capabilities().schedule;
        let reports = packets().capabilities().choose_reports;
        // Standard ways to change the schedule and report periods are part of
        // PUS. Elsewhere they are functions that each mission defines.
        Command::all().filter(move |c| match c.operation {
            Operation::ConnectionTest | Operation::Function(_) => true,
            Operation::ReportPeriod | Operation::Request { .. } => reports,
            Operation::Schedule(_) => scheduling,
        })
    }

    /// The command that does this to the on-board schedule.
    pub fn scheduling(operation: ScheduleOperation) -> Option<Command> {
        Command::offered().find(|c| c.operation == Operation::Schedule(operation))
    }

    /// Several apps can offer the same command. The short name means the first
    /// of them; the others are written `SUBSYSTEM.APP.NAME`.
    pub fn path(self) -> String {
        let subsystem = self.app.subsystem;
        let first = Command::all().find(|c| c.app.subsystem == subsystem && c.name == self.name);
        if first.is_none_or(|c| c == self) { format!("{}.{}", subsystem.key, self.name) } else { self.full_path() }
    }

    pub fn full_path(self) -> String {
        format!("{}.{}.{}", self.app.subsystem.key, self.app.key, self.name)
    }

    pub fn by_path(path: &str) -> Option<Command> {
        let same = |name: String| name.eq_ignore_ascii_case(path);
        Command::offered().find(|c| same(c.path())).or_else(|| Command::offered().find(|c| same(c.full_path())))
    }

    /// Text that searches look through.
    pub fn search_text(self) -> String {
        let (app, subsystem) = (self.app, self.app.subsystem);
        format!("{} {} {} {} {} 0x{:x}", self.path(), self.full_path(), self.title, subsystem.name, app.name, app.apid)
    }

    pub fn manages_schedule(self) -> bool {
        matches!(self.operation, Operation::Schedule(_))
    }
}

impl std::fmt::Debug for Command {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str(&self.path())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mission::demo::apps;

    #[test]
    fn names_are_unique_and_short_where_possible() {
        for command in Command::all() {
            assert_eq!(Command::by_path(&command.path()), Some(command));
            assert_eq!(Command::by_path(&command.full_path()), Some(command));
        }
        assert_eq!(Command::by_path("OBC.PING").unwrap().app, apps::CORE);
        assert_eq!(Command::by_path("obc.data.ping").unwrap().app, apps::DATA);
    }

    #[test]
    fn commands_are_well_formed() {
        for command in Command::all() {
            assert_eq!(command.shows.app.subsystem, command.app.subsystem, "{command:?}");
            for arg in command.args {
                assert!(arg.check(arg.default).is_ok(), "{command:?} {}", arg.name);
                // Options that every command takes.
                assert!(arg.name != "ack" && arg.name != "at");
            }
        }
    }

    #[test]
    fn whole_numbers_may_be_hexadecimal() {
        let apid = &Command::by_path("OBC.DELETE_SCHEDULED").unwrap().args[0];
        assert_eq!(apid.check("0x101"), Ok("257".into()));
        assert!(apid.check("9999").unwrap_err().contains("whole number"));
    }
}
