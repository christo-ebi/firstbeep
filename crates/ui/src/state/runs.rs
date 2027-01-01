use firstbeep_core::ground::Ground;
use firstbeep_core::language::Runsheet;
use firstbeep_core::mission::{Subsystem, mission};
use firstbeep_core::run::{Action, ProcedureRun, QueueRun, Run, RunsheetRun, Task};
use leptos::prelude::*;

use super::shared::renew_listeners;
use crate::link::act;

/// What is being carried out, and what was. The server does it for everyone, and
/// writes it into the recording.
///
/// Only one queue, runsheet, procedure or test may command the bench at a time.
#[derive(Clone, Copy)]
pub struct Runs {
    /// The queue from the command box, running or last finished.
    pub queue: RwSignal<Option<QueueRun>>,
    pub sheet: RwSignal<Option<RunsheetRun>>,
    pub procedure: RwSignal<Option<ProcedureRun>>,
    /// A test script is running on the server.
    is_testing: RwSignal<bool>,
    /// Who started what is running, if that is known.
    pub by: RwSignal<String>,
    // Finished ones, newest first.
    pub past_queues: RwSignal<Vec<QueueRun>>,
    pub past_sheets: RwSignal<Vec<RunsheetRun>>,
    pub past_procedures: RwSignal<Vec<ProcedureRun>>,
    /// What the screens show, to notice changes.
    shown: StoredValue<Vec<Run>>,
}

impl Runs {
    pub(super) fn renew_listeners(self) {
        renew_listeners(self.queue);
        renew_listeners(self.sheet);
        renew_listeners(self.procedure);
        renew_listeners(self.is_testing);
        renew_listeners(self.by);
        renew_listeners(self.past_queues);
        renew_listeners(self.past_sheets);
        renew_listeners(self.past_procedures);
    }

    pub(super) fn new() -> Runs {
        Runs {
            queue: RwSignal::new(None),
            sheet: RwSignal::new(None),
            procedure: RwSignal::new(None),
            is_testing: RwSignal::new(false),
            by: RwSignal::new(String::new()),
            past_queues: RwSignal::new(vec![]),
            past_sheets: RwSignal::new(vec![]),
            past_procedures: RwSignal::new(vec![]),
            shown: StoredValue::new(vec![]),
        }
    }

    pub fn is_queue_running(self) -> bool {
        self.queue.with(|r| r.as_ref().is_some_and(|r| !r.is_over()))
    }

    pub fn is_procedure_running(self) -> bool {
        self.procedure.with(|r| r.as_ref().is_some_and(|r| !r.queue.is_over()))
    }

    /// Where the runsheet is kept that is being run, or waits for someone.
    pub fn active_sheet(self) -> Option<String> {
        self.sheet.with(|r| r.as_ref().filter(|r| !r.is_over()).map(|r| r.sheet.clone()))
    }

    pub fn is_busy(self) -> bool {
        self.is_testing.get() || self.is_queue_running() || self.is_procedure_running() || self.active_sheet().is_some()
    }

    /// Starts, steers or ends something. If it is not possible, the user is told.
    pub fn act(self, action: Action) {
        act(&action);
    }

    /// Another session is shown, which can hold more of what is over.
    pub(super) fn forget_shown(self) {
        self.shown.set_value(vec![]);
    }

    /// Takes over what has changed.
    pub(super) fn show(self, ground: &Ground) {
        let is_testing = ground.tests.running().is_some();
        if self.is_testing.get_untracked() != is_testing {
            self.is_testing.set(is_testing);
        }
        let last: Vec<Run> = ground.runs.last().cloned().collect();
        let is_known = |run: &Run| self.shown.with_value(|shown| shown.contains(run));
        let new: Vec<Run> = last.iter().filter(|run| !is_known(run)).cloned().collect();
        if new.is_empty() {
            return;
        }
        let has_ended = new.iter().any(Run::is_over);
        self.shown.set_value(last);
        self.by.set(ground.runs.running().map(|run| run.by.clone()).unwrap_or_default());
        for run in new {
            match run.what {
                Task::Queue(run) => self.queue.set(Some(run)),
                Task::Sheet(run) => self.sheet.set(Some(run)),
                Task::Procedure(run) => self.procedure.set(Some(run)),
            }
        }
        if has_ended {
            let (mut queues, mut sheets, mut procedures) = (vec![], vec![], vec![]);
            for run in ground.runs.past().rev().cloned() {
                match run.what {
                    Task::Queue(run) => queues.push(run),
                    Task::Sheet(run) => sheets.push(run),
                    Task::Procedure(run) => procedures.push(run),
                }
            }
            self.past_queues.set(queues);
            self.past_sheets.set(sheets);
            self.past_procedures.set(procedures);
        }
    }

    pub fn start_queue(self, text: String, subsystem: Option<Subsystem>) {
        self.act(Action::StartQueue {
            text,
            subsystem: subsystem.map_or(String::new(), |subsystem| subsystem.key.into()),
        });
    }

    pub fn start_procedure(self, procedure: usize) {
        if let Some(procedure) = mission().procedures.get(procedure) {
            self.act(Action::StartProcedure(procedure.id.into()));
        }
    }

    /// Runs the chosen lines of a runsheet, all at once or one per press.
    pub fn start_sheet(self, key: String, sheet: &Runsheet, lines: &[usize], is_single: bool) {
        self.act(Action::StartSheet { key, lines: lines.to_vec(), is_single, text: sheet.to_text() });
    }

    pub fn stop(self) {
        self.act(Action::Stop);
    }
}
