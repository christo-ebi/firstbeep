//! Suggestions while typing: what could come next.

use super::condition::condition_words;
use super::entry::split_expect;
use super::{after_word, find_param, parse};
use crate::mission::{ArgDef, ArgKind, Command, Param, Subsystem, capabilities};

/// What choosing a suggestion does.
#[derive(Clone, PartialEq, Debug)]
pub enum Action {
    /// Replaces the text in the box.
    Insert(String),
    OpenSubsystem(Subsystem),
    OpenParam(Param),
}

#[derive(Clone, PartialEq, Debug)]
pub struct Completion {
    pub label: String,
    pub detail: String,
    /// Short note beside the label, such as `Critical`.
    pub tag: &'static str,
    pub action: Action,
    /// Parameter whose live value is shown.
    pub param: Option<Param>,
}

impl Completion {
    fn insert(label: &str, detail: &str, text: String) -> Completion {
        let action = Action::Insert(text);
        Completion { label: label.into(), detail: detail.into(), tag: "", action, param: None }
    }

    fn tagged(self, tag: &'static str) -> Completion {
        Completion { tag, ..self }
    }
}

const RECENT_SHOWN: usize = 2;
const COMMANDS_SHOWN: usize = 4;
const PARAMS_SHOWN: usize = 5;

const VERBS: [(&str, &str); 3] = [
    ("note", "Add a note to the charts and test record"),
    ("alert", "Tell me when a value crosses a line"),
    ("raw", "Decode or send a packet from hex bytes"),
];

/// Suggestions for the text typed so far. `subsystem` is the page the user is on, so
/// its commands and parameters come first.
pub fn complete(text: &str, subsystem: Option<Subsystem>, favourites: &[String], recent: &[String]) -> Vec<Completion> {
    let text = text.trim_start();
    if text.is_empty() {
        return start(subsystem, favourites, recent);
    }
    if after_word(text, "note").is_some() || after_word(text, "raw").is_some() {
        return vec![];
    }
    if let Some((_, condition)) = text.split_at_checked(6).filter(|(word, _)| word.eq_ignore_ascii_case("alert ")) {
        return conditions(condition, "alert ", subsystem);
    }
    // Only the step being typed is completed. Earlier ones are kept.
    let (before, step) = match text.rsplit_once(';') {
        Some((before, step)) => (format!("{}; ", before.trim_end()), step.trim_start()),
        None => (String::new(), text),
    };
    if let (command, Some(condition)) = split_expect(step) {
        let own = parse(command).ok().map(|request| request.command.app.subsystem).or(subsystem);
        return conditions(condition.trim_start(), &format!("{before}{command} expect "), own);
    }
    if let Some(options) = option_values(step, &before) {
        return options;
    }
    if let Ok(request) = parse(step) {
        return after_command(step, &before, request.command, request.at.is_some());
    }
    let has_command = step.split_whitespace().next().is_some_and(|word| Command::by_path(word).is_some());
    let mut found = commands(step, &before, subsystem);
    if has_command && step.contains(' ') {
        return found;
    }
    if !before.is_empty() {
        if "wait".starts_with(&step.to_lowercase()) {
            let wait = Completion::insert("wait 10s", "Pause before the next step", format!("{before}wait 10s; "));
            found.insert(0, wait);
        }
        return found;
    }
    found.truncate(COMMANDS_SHOWN);
    found.extend(places(step));
    found
}

fn start(subsystem: Option<Subsystem>, favourites: &[String], recent: &[String]) -> Vec<Completion> {
    let again = |text: &String, tag| Completion::insert(text, "", text.clone()).tagged(tag);
    let recent = recent.iter().rev().filter(|r| !favourites.contains(r)).take(RECENT_SHOWN);
    let mut list: Vec<Completion> = favourites.iter().map(|f| again(f, "Favourite")).collect();
    list.extend(recent.map(|r| again(r, "Recent")));
    list.extend(commands("", "", subsystem));
    list
}

/// Subsystems, parameters and other things to do that match a search.
fn places(search: &str) -> Vec<Completion> {
    let subsystems = Subsystem::all().filter(|u| matches(search, &format!("{} {}", u.key, u.name))).take(1);
    let params = Param::all().filter(|p| matches(search, &p.search_text())).take(PARAMS_SHOWN);
    let verbs = VERBS.iter().filter(|(word, _)| word.starts_with(&search.to_lowercase()));
    let subsystems = subsystems.map(|u| Completion {
        label: u.name.into(),
        detail: "Open subsystem".into(),
        tag: "Subsystem",
        action: Action::OpenSubsystem(u),
        param: None,
    });
    let params = params.map(|p| Completion {
        label: p.name.into(),
        detail: p.path(),
        tag: "Open chart",
        action: Action::OpenParam(p),
        param: Some(p),
    });
    let verbs = verbs.map(|(word, detail)| Completion::insert(word, detail, format!("{word} ")));
    subsystems.chain(params).chain(verbs).collect()
}

fn matches(search: &str, text: &str) -> bool {
    let text = text.to_lowercase();
    search.to_lowercase().split_whitespace().all(|word| text.contains(word))
}

/// What can follow a command that is complete.
fn after_command(step: &str, before: &str, command: Command, is_timed: bool) -> Vec<Completion> {
    let can = capabilities();
    let typed = format!("{before}{}", step.trim_end());
    let mut list = vec![
        Completion::insert("expect", "Then check a value, as a quick test", format!("{typed} expect ")),
        Completion::insert(";", "Then add another step", format!("{typed}; ")),
    ];
    if can.schedule && !is_timed && !command.manages_schedule() {
        list.push(Completion::insert("at=", "Run it later, from the on-board schedule", format!("{typed} at=")));
    }
    if can.choose_reports && !step.to_lowercase().contains(" ack=") {
        list.push(Completion::insert("ack=", "Choose which reports to ask for", format!("{typed} ack=")));
    }
    list
}

const ACK_VALUES: [(&str, &str); 5] = [
    ("none", "Ask for no success reports"),
    ("all", "Report every step"),
    ("accept", "Report acceptance only"),
    ("complete", "Report completion only"),
    ("accept,complete", "Report acceptance and completion"),
];
const AT_VALUES: [(&str, &str); 4] =
    [("+1m", "In one minute"), ("+10m", "In ten minutes"), ("+1h", "In one hour"), ("12:00:00", "At a UTC time today")];

/// Values for `ack=` and `at=`, while one of them is being typed.
fn option_values(step: &str, before: &str) -> Option<Vec<Completion>> {
    let (command, word) = step.rsplit_once(' ')?;
    if parse(command).is_err() || parse(step).is_ok() {
        return None;
    }
    let (name, typed) = word.split_once('=')?;
    let values: &[(&str, &str)] = match name.to_lowercase().as_str() {
        "ack" => &ACK_VALUES,
        "at" => &AT_VALUES,
        _ => return None,
    };
    let fitting = values.iter().filter(|(value, _)| value.starts_with(&typed.to_lowercase()));
    let insert = |value| format!("{before}{command} {name}={value}");
    Some(fitting.map(|(value, detail)| Completion::insert(value, detail, insert(value))).collect())
}

/// Parameters, then signs or states, for a condition being typed.
fn conditions(typed: &str, before: &str, subsystem: Option<Subsystem>) -> Vec<Completion> {
    let words = condition_words(typed);
    let Some(name) = words.first().filter(|_| words.len() > 1 || typed.ends_with(' ')) else {
        return condition_params(words.first().map_or("", String::as_str), before, subsystem);
    };
    let Ok(param) = find_param(name, subsystem) else { return vec![] };
    if !param.is_number() && words.len() <= 2 {
        let states = param.states.iter();
        return states.map(|s| Completion::insert(s, param.name, format!("{before}{name} = {s}"))).collect();
    }
    if words.len() > 1 {
        return vec![];
    }
    let signs = [(">", "goes above"), ("<", "goes below")];
    signs.iter().map(|(sign, detail)| Completion::insert(sign, detail, format!("{before}{name} {sign} "))).collect()
}

fn condition_params(search: &str, before: &str, subsystem: Option<Subsystem>) -> Vec<Completion> {
    let mut found: Vec<Param> = Param::all().filter(|p| matches(search, &p.search_text())).collect();
    found.sort_by_key(|p| Some(p.app.subsystem) != subsystem);
    let suggestion = |param: Param| {
        let name = if Some(param.app.subsystem) == subsystem { param.id.to_string() } else { param.path() };
        let insert = Completion::insert(&name, param.name, format!("{before}{name} "));
        Completion { param: Some(param), ..insert }
    };
    found.into_iter().map(suggestion).collect()
}

/// Commands, their arguments, or values for an argument.
fn commands(step: &str, before: &str, subsystem: Option<Subsystem>) -> Vec<Completion> {
    let Some((head, word)) = step.rsplit_once(' ') else { return command_names(step, before, subsystem) };
    let Some(command) = head.split_whitespace().next().and_then(Command::by_path) else { return vec![] };
    let Some((name, value)) = word.split_once('=') else {
        let given = |arg: &ArgDef| has_arg(head, arg);
        let open = command.args.iter().filter(|a| !given(a) && a.name.starts_with(word));
        return open
            .map(|a| Completion::insert(&format!("{}=", a.name), a.help, format!("{before}{head} {}=", a.name)))
            .collect();
    };
    let Some(arg) = command.args.iter().find(|a| a.name == name) else { return vec![] };
    let insert = |value: &str| {
        let text = format!("{before}{head} {name}={value}");
        // Goes straight on to the next argument that has no value yet.
        match command.args.iter().find(|a| !has_arg(&text, a)) {
            Some(next) => format!("{text} {}=", next.name),
            None => text,
        }
    };
    match arg.kind {
        ArgKind::Choice { options, .. } if !options.contains(&value) => options
            .iter()
            .filter(|o| o.to_lowercase().starts_with(&value.to_lowercase()))
            .map(|o| Completion::insert(o, arg.help, insert(o)))
            .collect(),
        ArgKind::Number { low, high, eng } if value.is_empty() => {
            let detail = format!("{}, {low} to {high} {eng}", arg.help);
            vec![Completion::insert(arg.default, detail.trim_end(), insert(arg.default))]
        }
        ArgKind::Whole { low, high } if value.is_empty() => {
            let detail = format!("{}, {low} to {high}", arg.help);
            vec![Completion::insert(arg.default, &detail, insert(arg.default))]
        }
        _ => vec![],
    }
}

fn has_arg(text: &str, arg: &ArgDef) -> bool {
    text.split_whitespace().filter_map(|word| word.split_once('=')).any(|(name, _)| name == arg.name)
}

fn command_names(search: &str, before: &str, subsystem: Option<Subsystem>) -> Vec<Completion> {
    if Command::by_path(search).is_some_and(|c| c.args.is_empty()) {
        return vec![];
    }
    let lower = search.to_lowercase();
    let mut found: Vec<Command> =
        Command::offered().filter(|c| c.search_text().to_lowercase().contains(&lower)).collect();
    found.sort_by_key(|c| (Some(c.app.subsystem) != subsystem, !c.path().to_lowercase().starts_with(&lower)));
    let suggestion = |command: Command| {
        let path = command.path();
        let text = command.args.first().map_or(path.clone(), |a| format!("{path} {}=", a.name));
        let tag = if command.critical { "Critical" } else { "" };
        Completion::insert(&path, command.title, format!("{before}{text}")).tagged(tag)
    };
    found.into_iter().map(suggestion).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mission::demo::{params, subsystems};

    fn suggestions(text: &str) -> Vec<Completion> {
        complete(text, None, &[], &[])
    }

    fn labels(text: &str) -> Vec<String> {
        suggestions(text).into_iter().map(|c| c.label).collect()
    }

    #[test]
    fn the_first_suggestion_always_leads_to_a_valid_command() {
        for command in Command::all() {
            let mut text = command.path();
            for _ in 0..8 {
                match commands(&text, "", None).first().map(|c| c.action.clone()) {
                    Some(Action::Insert(next)) => text = next,
                    _ => break,
                }
            }
            assert_eq!(parse(&text).map(|r| r.command), Ok(command), "{text}");
        }
    }

    #[test]
    fn search_finds_places_and_guides_every_step() {
        assert_eq!(suggestions("battery temp")[0].action, Action::OpenParam(params::BAT_TEMP));
        assert_eq!(labels("heat")[0], "EPS.SET_HEATER");
        assert!(suggestions("EPS.SET_HEATER state=ON expect ")[0].param.is_some());
        assert_eq!(labels("EPS.SET_HEATER state=ON expect HEATER ")[0], "OFF");
        assert_eq!(labels("OBC.PING; w")[0], "wait 10s");
        let next = Action::Insert("OBC.PING; EPS.SET_HEATER state=OFF".into());
        assert_eq!(suggestions("OBC.PING; EPS.SET_HEATER state=")[0].action, next);
        assert!(labels("température é").is_empty());
    }

    #[test]
    fn the_subsystem_on_screen_and_favourites_come_first() {
        assert!(complete("", Some(subsystems::ADC), &[], &[])[0].label.starts_with("ADC."));
        let favourites = ["OBC.PING".to_string()];
        assert_eq!(complete("", None, &favourites, &favourites)[0].tag, "Favourite");
    }

    #[test]
    fn options_are_offered_and_completed() {
        assert_eq!(labels("OBC.PING ack=no"), ["none"]);
        assert_eq!(labels("OBC.PING at="), ["+1m", "+10m", "+1h", "12:00:00"]);
        assert_eq!(labels("OBC.PING ack=none"), ["expect", ";", "at="]);
        assert_eq!(labels("OBC.RESET_SCHEDULE"), ["expect", ";", "ack="]);
    }
}
