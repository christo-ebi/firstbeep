use firstbeep_proto::Ack;

use super::condition::condition_words;
use super::{CommandRequest, Condition, after_word, parse};
use crate::format;
use crate::mission::Subsystem;
use crate::wire::RawPacket;

/// One step of a queue, a runsheet line or a test procedure.
#[derive(Clone, PartialEq, Debug)]
pub enum Step {
    Send(CommandRequest),
    /// The command just sent must report what it was asked to.
    Reports,
    /// The condition must become true within so many seconds.
    Expect(Condition, f64),
    /// Seconds to wait.
    Wait(f64),
}

impl Step {
    pub fn text(&self) -> String {
        match self {
            Step::Send(request) => request.text(),
            Step::Reports => "The requested reports arrive".into(),
            Step::Expect(condition, within) => format!("{} within {}", condition.text(), format::span(*within)),
            Step::Wait(seconds) => format!("Wait {}", format::span(*seconds)),
        }
    }

    pub fn is_critical(&self) -> bool {
        matches!(self, Step::Send(request) if request.command.critical)
    }
}

/// What the text in the command box means.
#[derive(Clone, PartialEq, Debug)]
pub enum Entry {
    Command(CommandRequest),
    Queue(Vec<Step>),
    Note(String),
    Alert(Condition),
    Raw(RawPacket),
}

impl Entry {
    /// Needs a press and hold. Raw packets always do: nothing checks them first.
    pub fn is_critical(&self) -> bool {
        match self {
            Entry::Command(request) => request.command.critical,
            Entry::Queue(steps) => steps.iter().any(Step::is_critical),
            Entry::Raw(_) => true,
            Entry::Note(_) | Entry::Alert(_) => false,
        }
    }

    pub fn can_run(&self) -> bool {
        !matches!(self, Entry::Raw(raw) if !raw.sendable())
    }
}

/// Sending a command, and waiting for its reports if any were asked for. For a
/// time-tagged one these are the scheduler's.
pub fn send_steps(request: CommandRequest) -> Vec<Step> {
    let silent = request.ack == Ack::NONE && request.at.is_none();
    let send = Step::Send(request);
    if silent { vec![send] } else { vec![send, Step::Reports] }
}

/// Seconds a condition may take if no limit is given.
const DEFAULT_LIMIT: f64 = 30.0;
const LONGEST_WAIT: f64 = 3600.0;

fn duration(text: &str) -> Result<f64, String> {
    let wrong = || "Give a time, such as 30s or 2min".to_string();
    let text = text.replace(' ', "").to_lowercase();
    let cut = text.find(|c: char| !c.is_ascii_digit() && c != '.').unwrap_or(text.len());
    let (number, subsystem) = text.split_at_checked(cut).ok_or_else(wrong)?;
    let number: f64 = number.parse().map_err(|_| wrong())?;
    let seconds = match subsystem {
        "" | "s" | "sec" => number,
        "m" | "min" => number * 60.0,
        _ => return Err(wrong()),
    };
    if seconds > 0.0 && seconds <= LONGEST_WAIT {
        Ok(seconds)
    } else {
        Err("The time must be between 1 s and 1 h".into())
    }
}

fn expectation(text: &str, subsystem: Option<Subsystem>) -> Result<Step, String> {
    let words = condition_words(text);
    let condition = Condition::read(&words, subsystem)?;
    let limit = match words.get(3..) {
        None | Some([]) => DEFAULT_LIMIT,
        Some([word, time @ ..]) if word == "in" || word == "within" => duration(&time.concat())?,
        Some([word, ..]) => return Err(format!("Did not expect {word}. Write a time limit as: in 60s")),
    };
    Ok(Step::Expect(condition, limit))
}

/// Splits `EPS.SET_HEATER state=ON expect BUS_I > 1.9` before and after
/// `expect`.
pub(super) fn split_expect(text: &str) -> (&str, Option<&str>) {
    const WORD: &str = " expect";
    let lower = text.to_ascii_lowercase();
    let parts = lower.find(WORD).and_then(|at| {
        let (command, rest) = text.split_at_checked(at)?;
        let condition = rest.get(WORD.len()..)?;
        (condition.is_empty() || condition.starts_with(' ')).then_some((command, condition))
    });
    parts.map_or((text, None), |(command, condition)| (command, Some(condition)))
}

/// Reads one entry. A parameter without a subsystem is looked for on `subsystem` first.
pub fn read_entry(text: &str, subsystem: Option<Subsystem>) -> Result<Entry, String> {
    let text = text.trim();
    if let Some(note) = after_word(text, "note") {
        return if note.is_empty() { Err("Type the note".into()) } else { Ok(Entry::Note(note.into())) };
    }
    if let Some(alert) = after_word(text, "alert") {
        let words = condition_words(alert);
        let condition = Condition::read(&words, subsystem)?;
        if words.len() > 3 {
            return Err("An alert has no time limit. It stays until you remove it.".into());
        }
        return Ok(Entry::Alert(condition));
    }
    if let Some(hex) = after_word(text, "raw") {
        return RawPacket::from_hex(hex).map(Entry::Raw);
    }
    if !text.contains(';')
        && let (command, None) = split_expect(text)
        && after_word(text, "wait").or(after_word(text, "expect")).is_none()
    {
        return parse(command).map(Entry::Command);
    }
    read_queue(text, subsystem).map(Entry::Queue)
}

fn read_queue(text: &str, subsystem: Option<Subsystem>) -> Result<Vec<Step>, String> {
    let mut steps = vec![];
    // A check without a subsystem is about the subsystem of the last command.
    let mut subsystem = subsystem;
    for part in text.split(';').map(str::trim) {
        if part.is_empty() {
            return Err("Add another step after the semicolon".into());
        }
        if let Some(time) = after_word(part, "wait") {
            steps.push(Step::Wait(duration(time)?));
        } else if let Some(condition) = after_word(part, "expect") {
            steps.push(expectation(condition, subsystem)?);
        } else {
            let (command, condition) = split_expect(part);
            let request = parse(command)?;
            subsystem = Some(request.command.app.subsystem);
            steps.extend(send_steps(request));
            if let Some(condition) = condition {
                steps.push(expectation(condition, subsystem)?);
            }
        }
    }
    Ok(steps)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::language::{Comparison, find_param};
    use crate::mission::demo::params;

    fn queue(text: &str) -> Vec<Step> {
        match read_entry(text, None) {
            Ok(Entry::Queue(steps)) => steps,
            other => panic!("{text}: {other:?}"),
        }
    }

    #[test]
    fn a_plain_command_stays_a_command() {
        let entry = read_entry("eps.set_heater state=on", None).unwrap();
        assert!(matches!(entry, Entry::Command(_)) && !entry.is_critical());
    }

    #[test]
    fn a_check_is_about_the_subsystem_of_its_command() {
        let steps = queue("EPS.SET_HEATER state=ON expect BAT_TEMP>25 in 2 min");
        let warm = Condition { param: params::BAT_TEMP, comparison: Comparison::Above, value: 25.0 };
        assert!(matches!(steps.as_slice(), [Step::Send(_), Step::Reports, Step::Expect(c, 120.0)] if *c == warm));
        let on = Condition { param: params::HEATER, comparison: Comparison::Equal, value: 1.0 };
        assert_eq!(queue("EPS.SET_HEATER state=ON expect heater = on")[2], Step::Expect(on, 30.0));
        assert_eq!(find_param("EPS.BAT.BAT_TEMP", None), Ok(params::BAT_TEMP));
    }

    #[test]
    fn queues_keep_their_order() {
        let steps = queue("EPS.SET_HEATER state=ON; wait 30s; EPS.SET_HEATER state=OFF");
        let [Step::Send(_), Step::Reports, Step::Wait(30.0), Step::Send(_), Step::Reports] = steps.as_slice() else {
            panic!("{steps:?}")
        };
        assert!(read_entry("OBC.PING; EPS.SET_PAYLOAD_RAIL state=ON", None).unwrap().is_critical());
        // Without reports there is nothing to wait for.
        assert_eq!(queue("OBC.PING ack=none; OBC.PING").len(), 3);
    }

    #[test]
    fn mistakes_are_explained() {
        for (text, reason) in [
            ("OBC.PING;", "another step"),
            ("OBC.PING; wait", "time"),
            ("OBC.PING; wait 9h", "time"),
            ("OBC.PING expect", "Name a parameter"),
            ("OBC.PING expect CPU", "Add >"),
            ("OBC.PING expect CPU > NaN", "not a number"),
            ("OBC.PING expect CPU > 5 60s", "in 60s"),
            ("OBC.PING expect MODE > SAFE", "Use ="),
            ("alert NOPE < 1", "No parameter"),
            ("alert BUS_V < 27 in 3s", "no time limit"),
            ("note", "Type the note"),
            ("raw 1", "digits"),
            ("é", "No command"),
        ] {
            let error = read_entry(text, None).expect_err(text);
            assert!(error.contains(reason), "{text}: {error}");
        }
    }

    #[test]
    fn notes_may_contain_anything() {
        let note = "swapped harness; expect 5 > 3";
        assert_eq!(read_entry(&format!("note {note}"), None), Ok(Entry::Note(note.into())));
    }

    #[test]
    fn conditions_read_back_from_their_text() {
        for text in ["EPS.BUS_V < 27", "EPS.HEATER = ON", "THM.TANK_T > -3.5"] {
            let Ok(Entry::Alert(condition)) = read_entry(&format!("alert {text}"), None) else { panic!("{text}") };
            assert_eq!(condition.source(), text);
        }
    }
}
