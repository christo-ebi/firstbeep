//! A run as text. The server writes it into the recording whenever something
//! about it changes, so every screen can follow, it can be reported on later, and
//! it is known what was going on when a program ended.

use super::queue::StepResult;
use super::runsheet::RunLine;
use super::{LineResult, Mark, Phase, ProcedureRun, QueueRun, RunsheetRun, procedures};
use crate::language::{Condition, Entry, Line, read_entry, read_line, send_steps};
use crate::mission::Subsystem;

/// Something that is being carried out, or was.
#[derive(Clone, PartialEq, Debug)]
pub struct Run {
    /// Who started it. Empty if that is not known.
    pub by: String,
    /// Why it ended, if it was not by itself.
    pub note: String,
    pub what: Task,
}

#[derive(Clone, PartialEq, Debug)]
pub enum Task {
    Queue(QueueRun),
    Sheet(RunsheetRun),
    Procedure(ProcedureRun),
}

impl Run {
    pub fn new(by: String, what: Task) -> Run {
        Run { by, note: String::new(), what }
    }

    /// In a few words, such as `runsheet "Heater check"`.
    pub fn title(&self) -> String {
        match &self.what {
            Task::Queue(run) => format!("queue \"{}\"", run.text),
            Task::Sheet(run) => format!("runsheet \"{}\"", run.name),
            Task::Procedure(run) => format!("procedure \"{}\"", run.queue.text),
        }
    }

    pub fn started(&self) -> f64 {
        match &self.what {
            Task::Queue(run) | Task::Procedure(ProcedureRun { queue: run, .. }) => run.started,
            Task::Sheet(run) => run.started,
        }
    }

    pub fn is_over(&self) -> bool {
        match &self.what {
            Task::Queue(run) | Task::Procedure(ProcedureRun { queue: run, .. }) => run.is_over(),
            Task::Sheet(run) => run.is_over(),
        }
    }

    pub fn stop(&mut self, now: f64) {
        match &mut self.what {
            Task::Queue(run) | Task::Procedure(ProcedureRun { queue: run, .. }) => run.stop(),
            Task::Sheet(run) => run.stop(now),
        }
    }

    pub fn to_text(&self) -> String {
        let mut lines = match &self.what {
            Task::Queue(run) => {
                let subsystem = run.subsystem.map_or("", |subsystem| subsystem.key);
                queue_lines(run, join(&["queue", subsystem]))
            }
            Task::Procedure(run) => {
                let id = run.definition().map_or("", |procedure| procedure.id);
                queue_lines(&run.queue, join(&["procedure", id]))
            }
            Task::Sheet(run) => sheet_lines(run),
        };
        lines.insert(1, join(&["by", &self.by, &self.note]));
        lines.join("\n")
    }

    /// None for text that a later version may have written, or that belongs to
    /// another mission.
    pub fn read(text: &str) -> Option<Run> {
        let mut lines = text.lines().map(|line| line.split('\t').collect::<Vec<_>>());
        let head = lines.next()?;
        let by = lines.next()?;
        let ["by", by, note] = by[..] else { return None };
        let what = match head[..] {
            ["queue", subsystem] => {
                let subsystem = Subsystem::by_key(subsystem);
                Task::Queue(read_queue(lines, |text| match read_entry(text, subsystem).ok()? {
                    Entry::Queue(steps) => Some((steps, subsystem)),
                    Entry::Command(request) => Some((send_steps(request), subsystem)),
                    _ => None,
                })?)
            }
            ["procedure", id] => {
                let procedure = procedures().iter().position(|procedure| procedure.id == id)?;
                let steps = procedures().get(procedure)?.steps().ok()?;
                let queue = read_queue(lines, |_| Some((steps.clone(), None)))?;
                Task::Procedure(ProcedureRun { procedure, queue })
            }
            ["sheet", key, name] => Task::Sheet(read_sheet(lines, key, name)?),
            _ => return None,
        };
        Some(Run { by: by.into(), note: note.into(), what })
    }
}

/// Words between tabs. A word cannot pretend to be several.
fn join(words: &[&str]) -> String {
    let plain: Vec<String> = words.iter().map(|word| word.replace(['\t', '\n', '\r'], " ")).collect();
    plain.join("\t")
}

fn yes_no(is_so: bool) -> &'static str {
    if is_so { "yes" } else { "no" }
}

fn queue_lines(run: &QueueRun, head: String) -> Vec<String> {
    let end = match run.finished {
        None => "running",
        Some(_) if run.was_stopped => "stopped",
        Some(true) => "passed",
        Some(false) => "failed",
    };
    let state = join(&["state", &run.started.to_string(), &run.step_started.to_string(), end]);
    let mut lines = vec![head, state, join(&["text", &run.text])];
    let result = |r: &StepResult| join(&["result", yes_no(r.ok), &r.t.to_string(), &r.note]);
    lines.extend(run.results.iter().map(result));
    lines
}

fn read_queue<'a>(
    mut lines: impl Iterator<Item = Vec<&'a str>>,
    steps: impl Fn(&str) -> Option<(Vec<crate::language::Step>, Option<Subsystem>)>,
) -> Option<QueueRun> {
    let (state, text) = (lines.next()?, lines.next()?);
    let (["state", started, step_started, end], ["text", text]) = (&state[..], &text[..]) else { return None };
    let (steps, subsystem) = steps(text)?;
    let mut run = QueueRun::new((*text).into(), steps, started.parse().ok()?);
    run.subsystem = subsystem;
    run.step_started = step_started.parse().ok()?;
    run.was_stopped = *end == "stopped";
    run.finished = (*end != "running").then_some(*end == "passed");
    for line in lines {
        let ["result", ok, t, note] = line[..] else { return None };
        run.results.push(StepResult { ok: ok == "yes", t: t.parse().ok()?, note: note.into() });
    }
    Some(run)
}

const PHASES: [(Phase, &str); 6] = [
    (Phase::Running, "running"),
    (Phase::Paused, "paused"),
    (Phase::AtHold, "hold"),
    (Phase::Failed, "failed"),
    (Phase::Done, "done"),
    (Phase::Stopped, "stopped"),
];
const MARKS: [(Mark, &str); 3] = [(Mark::Ok, "ok"), (Mark::Failed, "failed"), (Mark::Skipped, "skipped")];

fn sheet_lines(run: &RunsheetRun) -> Vec<String> {
    let phase = PHASES.iter().find(|(phase, _)| *phase == run.phase).map_or("", |(_, name)| name);
    let ended = run.ended.map_or(String::new(), |t| t.to_string());
    let state = join(&[
        "state",
        &run.started.to_string(),
        &ended,
        &run.at.to_string(),
        phase,
        yes_no(run.is_single),
        yes_no(run.is_active()),
    ]);
    let mut lines = vec![join(&["sheet", &run.sheet, &run.name]), state];
    lines.extend(run.lines.iter().map(|line| {
        let (mark, t, note) = match &line.result {
            Some(result) => {
                let mark = MARKS.iter().find(|(mark, _)| *mark == result.mark).map_or("", |(_, name)| name);
                (mark, result.t.to_string(), result.note.as_str())
            }
            None => ("", String::new(), ""),
        };
        join(&["line", yes_no(line.is_chosen), mark, &t, note, &line.text])
    }));
    lines
}

fn read_sheet<'a>(mut lines: impl Iterator<Item = Vec<&'a str>>, key: &str, name: &str) -> Option<RunsheetRun> {
    let state = lines.next()?;
    let ["state", started, ended, at, phase, is_single, is_active] = state[..] else { return None };
    let mut all = vec![];
    for line in lines {
        let ["line", is_chosen, mark, t, note, text] = line[..] else { return None };
        let mark = MARKS.iter().find(|(_, name)| *name == mark).map(|(mark, _)| *mark);
        let result = match mark {
            Some(mark) => Some(LineResult { mark, t: t.parse().ok()?, note: note.into() }),
            None => None,
        };
        all.push(RunLine {
            text: text.into(),
            line: read_line(text).unwrap_or(Line::Comment),
            is_chosen: is_chosen == "yes",
            result,
        });
    }
    let phase = PHASES.iter().find(|(_, name)| *name == phase)?.0;
    Some(RunsheetRun::from_record(
        (key.into(), name.into()),
        all,
        at.parse().ok()?,
        phase,
        (started.parse().ok()?, ended.parse().ok()),
        (is_single == "yes", is_active == "yes"),
    ))
}

/// An alert that was raised.
#[derive(Clone, PartialEq, Debug)]
pub struct Raised {
    pub condition: Condition,
    pub value: f64,
}

impl Raised {
    pub fn to_text(&self) -> String {
        join(&["alert", &self.condition.source(), &self.value.to_string()])
    }

    pub fn read(text: &str) -> Option<Raised> {
        let words: Vec<&str> = text.split('\t').collect();
        let ["alert", condition, value] = words[..] else { return None };
        match read_entry(&format!("alert {condition}"), None).ok()? {
            Entry::Alert(condition) => Some(Raised { condition, value: value.parse().ok()? }),
            _ => None,
        }
    }

    /// For people.
    pub fn text(&self) -> String {
        format!("{} ({})", self.condition.text(), self.condition.param.text(self.value))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::language::Runsheet;
    use crate::mission::demo::subsystems;

    fn back(run: &Run) -> Run {
        Run::read(&run.to_text()).unwrap_or_else(|| panic!("{}", run.to_text()))
    }

    #[test]
    fn runs_read_back() {
        let Ok(Entry::Queue(steps)) = read_entry("EPS.PING; expect BUS_V > 27 in 5s", Some(subsystems::EPS)) else {
            panic!()
        };
        let mut queue = QueueRun::new("EPS.PING; expect BUS_V > 27 in 5s".into(), steps, 1.25);
        queue.subsystem = Some(subsystems::EPS);
        queue.results.push(StepResult { ok: true, t: 2.5, note: "Sent\tas\nTC 1".into() });
        let mut run = Run::new("Ann".into(), Task::Queue(queue));
        let read = back(&run);
        assert_eq!((read.by.as_str(), read.title(), read.started()), ("Ann", run.title(), 1.25));
        run.stop(3.0);
        assert!(back(&run).is_over());

        let run = Run::new(String::new(), Task::Procedure(ProcedureRun::new(1, 7.0).unwrap()));
        assert_eq!(back(&run), run);

        let sheet = Runsheet::from_text("runsheet: A\nwait 1s\n# text\nhold Look\n", 0, "").unwrap();
        let run = RunsheetRun::new("a.txt".into(), &sheet, &[0, 2], true, 4.0).unwrap();
        let mut run = Run { by: "Bo".into(), note: "why".into(), what: Task::Sheet(run) };
        assert_eq!(back(&run), run);
        run.stop(9.0);
        assert_eq!(back(&run), run);
    }

    #[test]
    fn alerts_read_back_and_nonsense_is_nothing() {
        let Ok(Entry::Alert(condition)) = read_entry("alert EPS.BUS_V < 27", None) else { panic!() };
        let raised = Raised { condition, value: 26.5 };
        assert_eq!(Raised::read(&raised.to_text()), Some(raised));
        for nonsense in ["", "alert\tX\t1", "queue\tEPS", "sheet\ta\tb\nby\t\t\nstate", "procedure\tNO\nby\t\t"] {
            assert!(Run::read(nonsense).is_none() && Raised::read(nonsense).is_none(), "{nonsense}");
        }
    }
}
