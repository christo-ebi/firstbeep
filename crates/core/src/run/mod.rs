//! Carries out lists of steps, one at a time.
//!
//! - [`QueueRun`]: steps typed in the command box. The other two build on it.
//! - [`RunsheetRun`]: a runsheet, with pauses, hold points and skipping.
//! - [`ProcedureRun`]: a test procedure with a verdict.
//!
//! A [`Runner`] carries out one of them at a time, as [`Action`]s tell it. [`Run`]
//! is what a recording says about it, and [`RunLog`] what a session has of them.
//!
//! The server runs test scripts by itself. [`TestLog`] shows what they did.
//!
//! Each of the three has a `poll` that is called many times a second and says whether
//! anything changed. Only one of them may command the bench at a time.

mod action;
mod alert;
mod procedure;
mod queue;
mod record;
mod run_log;
mod runner;
mod runsheet;
mod test_log;

pub use crate::mission::Procedure;
pub use action::Action;
pub use alert::Alert;
pub use procedure::{ProcedureRun, procedures};
pub use queue::{QueueRun, StepResult};
pub use record::{Raised, Run, Task};
pub use run_log::RunLog;
pub use runner::{News, Runner};
pub use runsheet::{LineResult, Mark, Phase, RunsheetRun};
pub use test_log::{TestLine, TestLog, TestRun, TestStep, Verdict};
