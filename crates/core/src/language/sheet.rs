//! Runsheets: named lists of lines that are run in order. Each line is written
//! like an entry in the command box. Comments, hold points and lines that
//! record telemetry exist only here.

use super::{Entry, Step, after_word, find_param, read_entry, send_steps};
use crate::limits::RUNSHEET_LINES;
use crate::mission::Param;

#[derive(Clone, PartialEq, Debug)]
pub struct Runsheet {
    pub id: u32,
    pub name: String,
    pub lines: Vec<String>,
    /// Parameters shown as tiles while the runsheet is open.
    pub watch: Vec<Param>,
}

const NAME: &str = "runsheet:";
const WATCH: &str = "watch:";

impl Runsheet {
    /// The file format: a heading, then one line per step.
    pub fn to_text(&self) -> String {
        let mut text = format!("{NAME} {}\n", self.name);
        if !self.watch.is_empty() {
            let names: Vec<String> = self.watch.iter().map(|p| p.path()).collect();
            text.push_str(&format!("{WATCH} {}\n", names.join(", ")));
        }
        for line in &self.lines {
            text.push_str(line);
            text.push('\n');
        }
        text
    }

    /// Reads a file. `fallback` is the name if the file has none.
    pub fn from_text(text: &str, id: u32, fallback: &str) -> Result<Runsheet, String> {
        let mut rest = text.lines().map(str::trim).filter(|l| !l.is_empty()).peekable();
        let name = rest.next_if(|l| l.starts_with(NAME)).and_then(|l| l.strip_prefix(NAME)).map(str::trim);
        let watched = rest.next_if(|l| l.starts_with(WATCH)).and_then(|l| l.strip_prefix(WATCH));
        let mut watch = vec![];
        let mut lines = vec![];
        for name in watched.unwrap_or_default().split(',').map(str::trim).filter(|n| !n.is_empty()) {
            match find_param(name, None) {
                Ok(param) if !watch.contains(&param) => watch.push(param),
                Ok(_) => {}
                // Kept as a line, where the mistake is explained.
                Err(_) => lines.push(format!("watch {name}")),
            }
        }
        lines.extend(rest.map(str::to_string));
        if lines.len() > RUNSHEET_LINES {
            return Err(format!("A runsheet can have {RUNSHEET_LINES} lines. This one has {}.", lines.len()));
        }
        let name = name.filter(|n| !n.is_empty()).unwrap_or(fallback).to_string();
        Ok(Runsheet { id, name, lines, watch })
    }

    /// Parameters worth watching for the commands in this runsheet.
    pub fn suggested(&self) -> Vec<Param> {
        let mut found = vec![];
        for step in self.lines.iter().filter_map(|l| read_line(l).ok()).flat_map(Line::into_steps) {
            let param = match step {
                Step::Send(request) => request.command.shows,
                Step::Expect(condition, _) => condition.param,
                Step::Reports | Step::Wait(_) => continue,
            };
            if !found.contains(&param) && !self.watch.contains(&param) {
                found.push(param);
            }
        }
        found
    }

    /// Number of lines with a mistake.
    pub fn problems(&self) -> usize {
        self.lines.iter().filter(|l| read_line(l).is_err()).count()
    }
}

#[derive(Clone, PartialEq, Debug)]
pub enum Line {
    Comment,
    /// Waits for a person to continue. The text says what to check.
    Hold(String),
    Note(String),
    /// Shows live values in place, and records them when run.
    Watch(Vec<Param>),
    Steps(Vec<Step>),
}

impl Line {
    pub fn is_critical(&self) -> bool {
        matches!(self, Line::Steps(steps) if steps.iter().any(Step::is_critical))
    }

    pub fn kind(&self) -> &'static str {
        match self {
            Line::Comment => "Comment",
            Line::Hold(_) => "Hold point",
            Line::Note(_) => "Note",
            Line::Watch(_) => "Telemetry",
            Line::Steps(steps) => match steps.as_slice() {
                [Step::Wait(_)] => "Wait",
                [Step::Expect(..)] => "Check",
                [Step::Send(request), ..] if request.at.is_some() => "Time-tagged command",
                [Step::Send(_)] => "Command, no reports",
                [Step::Send(_), Step::Reports] => "Command",
                _ => "Command and check",
            },
        }
    }

    fn into_steps(self) -> Vec<Step> {
        if let Line::Steps(steps) = self { steps } else { vec![] }
    }
}

pub fn read_line(text: &str) -> Result<Line, String> {
    let text = text.trim();
    if text.is_empty() {
        return Err("This line is empty".into());
    }
    if text.starts_with('#') {
        return Ok(Line::Comment);
    }
    if let Some(reason) = after_word(text, "hold") {
        return Ok(Line::Hold(reason.into()));
    }
    if let Some(names) = after_word(text, "watch") {
        let names = names.split(',').map(str::trim).filter(|n| !n.is_empty());
        let params: Vec<Param> = names.map(|n| find_param(n, None)).collect::<Result<_, _>>()?;
        if params.is_empty() {
            return Err("Name a parameter to watch, such as OBC.MODE".into());
        }
        return Ok(Line::Watch(params));
    }
    match read_entry(text, None)? {
        Entry::Command(request) => Ok(Line::Steps(send_steps(request))),
        Entry::Queue(steps) => Ok(Line::Steps(steps)),
        Entry::Note(note) => Ok(Line::Note(note)),
        Entry::Alert(_) => Err("Alerts are set in the command box. Use expect to check a value here".into()),
        Entry::Raw(_) => Err("Raw packets can only be sent from the command box".into()),
    }
}

const EXAMPLES: [&str; 3] = [
    include_str!("../../../../missions/demo/runsheets/heater-check.txt"),
    include_str!("../../../../missions/demo/runsheets/mode-switch.txt"),
    include_str!("../../../../missions/demo/runsheets/transmit-power-sweep.txt"),
];

/// The runsheets of the demonstration.
pub fn examples() -> Vec<Runsheet> {
    (1..).zip(EXAMPLES).filter_map(|(id, text)| Runsheet::from_text(text, id, "Example").ok()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mission::demo::params;

    #[test]
    fn files_round_trip() {
        assert_eq!(examples().len(), EXAMPLES.len());
        for sheet in examples() {
            assert_eq!(sheet.problems(), 0, "{}", sheet.name);
            assert_eq!(Runsheet::from_text(&sheet.to_text(), sheet.id, "x"), Ok(sheet));
        }
        let plain = Runsheet::from_text("OBC.PING\r\n\r\nwait 3s", 4, "bench.txt").unwrap();
        assert_eq!((plain.name.as_str(), plain.lines.len()), ("bench.txt", 2));
        assert!(Runsheet::from_text(&"OBC.PING\n".repeat(RUNSHEET_LINES + 1), 1, "x").is_err());
    }

    #[test]
    fn unknown_tiles_are_kept_as_a_visible_mistake() {
        let text = "runsheet: A\nwatch: OBC.MODE, OLD.NAME, OBC.MODE\nOBC.PING";
        let sheet = Runsheet::from_text(text, 1, "x").unwrap();
        assert_eq!((sheet.watch.len(), sheet.lines[0].as_str(), sheet.problems()), (1, "watch OLD.NAME", 1));
        assert_eq!(sheet.suggested(), [params::CPU]);
    }

    #[test]
    fn some_entries_make_no_sense_in_a_runsheet() {
        for line in ["raw 19 01", "alert BUS_V < 2", "", "é", "watch", "watch NOPE"] {
            assert!(read_line(line).is_err(), "{line}");
        }
        assert_eq!(read_line("HOLD"), Ok(Line::Hold(String::new())));
    }
}
