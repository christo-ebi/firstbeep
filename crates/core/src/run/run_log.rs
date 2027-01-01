//! What was carried out, as the recording tells it.

use super::{Run, Task};
use crate::bounded::Bounded;
use crate::limits::FINISHED_RUNS;

/// All runs of a session.
pub struct RunLog {
    /// The last of each kind, running or over: queue, runsheet, procedure.
    last: [Option<Run>; 3],
    past: Bounded<Run>,
}

fn place(what: &Task) -> usize {
    match what {
        Task::Queue(_) => 0,
        Task::Sheet(_) => 1,
        Task::Procedure(_) => 2,
    }
}

impl RunLog {
    pub(crate) fn new() -> RunLog {
        RunLog { last: [const { None }; 3], past: Bounded::new(FINISHED_RUNS) }
    }

    pub fn take(&mut self, run: Run) {
        let is_known = |old: &Run| old.started() == run.started() && place(&old.what) == place(&run.what);
        if run.is_over() && !self.past.iter().any(is_known) {
            self.past.push(run.clone());
        }
        if let Some(last) = self.last.get_mut(place(&run.what)) {
            *last = Some(run);
        }
    }

    pub fn running(&self) -> Option<&Run> {
        self.last.iter().flatten().find(|run| !run.is_over())
    }

    pub fn last(&self) -> impl Iterator<Item = &Run> {
        self.last.iter().flatten()
    }

    /// Finished ones, oldest first.
    pub fn past(&self) -> impl DoubleEndedIterator<Item = &Run> {
        self.past.iter()
    }
}
