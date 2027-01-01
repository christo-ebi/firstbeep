//! Puts procedures and runsheets together from what the server wrote about them.
//! Each time something changed, it wrote down the whole run. The last time counts.

use std::collections::BTreeMap;

use firstbeep_core::format;
use firstbeep_core::run::{Mark, Phase, Procedure, ProcedureRun, Run, RunsheetRun, Task};
use firstbeep_link::record::seconds;
use firstbeep_link::session::Result;
use firstbeep_link::{Reader, Record, RecordKind};

use super::PAGE;
use super::requirements;
use super::run::{Item, Kind, Standing, Step, StepMark};

#[derive(Default)]
pub struct Found {
    pub items: Vec<Item>,
    /// First records of runs that cannot be read, for example because the
    /// mission file no longer has the procedure.
    pub unreadable: Vec<u64>,
}

/// All procedures and runsheets, oldest first.
pub fn find(reader: &Reader) -> Result<Found> {
    let mut finder = Finder::default();
    let mut after = 0;
    loop {
        let page = reader.records_of(RecordKind::Run, after, PAGE)?;
        let Some(last) = page.last() else { break };
        after = last.id;
        page.iter().for_each(|record| finder.take(record));
    }
    finder.close();
    Ok(finder.found)
}

#[derive(Default)]
struct Finder {
    found: Found,
    present: Option<Present>,
    /// When the last run that cannot be read had begun.
    unreadable: Option<String>,
}

/// The run that is being put together.
struct Present {
    /// As it was last.
    run: Run,
    first: (u64, i64),
    last: (u64, i64),
    /// Lines that failed at some time: when, and why. A line that is tried again
    /// loses this in later records.
    failures: BTreeMap<(usize, String), String>,
}

fn kind_of(run: &Run) -> Option<Kind> {
    match run.what {
        Task::Procedure(_) => Some(Kind::Procedure),
        Task::Sheet(_) => Some(Kind::Sheet),
        // Typed in the command box, and gone afterwards. Not a test.
        Task::Queue(_) => None,
    }
}

impl Finder {
    fn take(&mut self, record: &Record) {
        let text = String::from_utf8_lossy(&record.bytes);
        let Some(run) = Run::read(&text) else { return self.note_unreadable(record.id, &text) };
        if kind_of(&run).is_none() {
            return;
        }
        let is_same = |old: &Present| kind_of(&old.run) == kind_of(&run) && old.run.started() == run.started();
        if !self.present.as_ref().is_some_and(is_same) {
            self.close();
        }
        let at = (record.id, record.t);
        let present = self.present.get_or_insert_with(|| Present {
            run: run.clone(),
            first: at,
            last: at,
            failures: BTreeMap::new(),
        });
        if let Task::Sheet(sheet) = &run.what {
            for (line, _) in sheet.texts().enumerate() {
                if let Some(result) = sheet.result(line).filter(|result| result.mark == Mark::Failed) {
                    present.failures.insert((line, format::clock_ms(result.t)), result.note.clone());
                }
            }
        }
        (present.run, present.last) = (run, at);
    }

    fn note_unreadable(&mut self, record: u64, text: &str) {
        // Alerts are here too, and queues that no report is about.
        if !text.starts_with("procedure\t") && !text.starts_with("sheet\t") {
            return;
        }
        // The third line says when it began, so that it is counted once.
        let started = text.lines().nth(2).and_then(|state| state.split('\t').nth(1)).unwrap_or_default();
        if self.unreadable.as_deref() != Some(started) {
            self.unreadable = Some(started.into());
            self.found.unreadable.push(record);
        }
    }

    fn close(&mut self) {
        let Some(present) = self.present.take() else { return };
        let Some(kind) = kind_of(&present.run) else { return };
        let mut item = Item::begun(kind, present.first.0, present.first.1);
        (item.last, item.until) = present.last;
        (item.by, item.sign) = (present.run.by.clone(), present.run.title());
        match &present.run.what {
            Task::Procedure(run) => describe_procedure(&mut item, run, &present.run.note),
            Task::Sheet(run) => describe_sheet(&mut item, run, &present),
            Task::Queue(_) => return,
        }
        if !item.has_ended {
            item.why = format!("There is nothing more about it after {} UTC", format::clock_ms(seconds(item.until)));
        }
        if seconds(item.from) - present.run.started() > 5.0 {
            item.remarks.push(format!(
                "It had begun at {} UTC, before this recording. What it did until then is not here",
                format::clock(present.run.started())
            ));
        }
        self.found.items.push(item);
    }
}

fn describe_procedure(item: &mut Item, run: &ProcedureRun, note: &str) {
    let definition: Option<&Procedure> = run.definition();
    item.title = run.queue.text.clone();
    item.place = definition.map_or(String::new(), |procedure| procedure.id.into());
    item.requirements = definition.map_or(vec![], |procedure| requirements::listed(procedure.requirement));
    let step = |(i, step): (usize, &firstbeep_core::language::Step)| {
        let result = run.queue.results.get(i);
        Step {
            t: result.map(|result| result.t),
            line: Some(i as u64 + 1),
            mark: match result {
                Some(result) if result.ok => StepMark::Ok,
                Some(_) => StepMark::Wrong,
                None => StepMark::NotDone,
            },
            text: step.text(),
            note: result.map_or(String::new(), |result| result.note.clone()),
        }
    };
    item.steps = run.queue.steps.iter().enumerate().map(step).collect();
    let is_complete = item.steps.iter().all(|step| step.mark == StepMark::Ok);
    match run.queue.finished {
        None => {}
        Some(_) if run.queue.was_stopped => item.end(Standing::Open, "Stopped", stopped(note, &run.queue.verdict())),
        Some(true) if is_complete => item.end(Standing::Good, "Passed", note.into()),
        // Steps of a mission file that has changed since.
        Some(true) => {
            item.end(Standing::Open, "Not clear", "The steps in the mission file are not those that were run".into());
        }
        Some(false) => item.end(Standing::Bad, "Failed", run.queue.verdict()),
    }
}

fn stopped(note: &str, usual: &str) -> String {
    if note.is_empty() { usual.into() } else { note.into() }
}

fn describe_sheet(item: &mut Item, run: &RunsheetRun, present: &Present) {
    (item.title, item.place) = (run.name.clone(), run.sheet.clone());
    let step = |(i, text): (usize, &str)| {
        let result = run.result(i);
        let mark = match result.map(|result| result.mark) {
            Some(Mark::Ok) => StepMark::Ok,
            Some(Mark::Failed) => StepMark::Wrong,
            Some(Mark::Skipped) => StepMark::Skipped,
            None if text.trim().is_empty() || text.starts_with('#') => StepMark::Plain,
            None => StepMark::NotDone,
        };
        let not_chosen = if mark == StepMark::NotDone && !run.takes_part(i) { "Not chosen" } else { "" };
        Step {
            t: result.map(|result| result.t),
            line: Some(i as u64 + 1),
            mark,
            text: text.into(),
            note: result.map_or(not_chosen.into(), |result| result.note.clone()),
        }
    };
    item.steps = run.texts().enumerate().map(step).collect();
    let is_whole = item.steps.iter().all(|step| step.note != "Not chosen" || step.mark != StepMark::NotDone);
    let has_failed = item.steps.iter().any(|step| step.mark == StepMark::Wrong);
    let note = &present.run.note;
    match run.phase {
        Phase::Done if run.is_clean() && is_whole => item.end(Standing::Good, "Completed", note.clone()),
        Phase::Done if run.is_clean() => {
            item.end(Standing::Open, "Done in part", "Only some of its lines were chosen".into());
        }
        Phase::Done => item.end(Standing::Open, "Lines skipped", run.status()),
        Phase::Stopped if has_failed => item.end(Standing::Bad, "Failed", stopped(note, &run.status())),
        Phase::Stopped => item.end(Standing::Open, "Stopped", stopped(note, &run.status())),
        Phase::Running | Phase::Paused | Phase::AtHold | Phase::Failed => {}
    }
    for ((line, at), why) in &present.failures {
        let is_final = run.result(*line).is_some_and(|r| r.mark == Mark::Failed && format::clock_ms(r.t) == *at);
        if !is_final {
            item.remarks
                .push(format!("Line {} failed at {at} UTC ({why}). It was then tried again or skipped", line + 1));
        }
    }
}
