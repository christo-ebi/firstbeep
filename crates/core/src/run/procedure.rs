//! Test procedures: a fixed list of steps with a verdict, tied to a
//! requirement. They come from the mission file.

use super::QueueRun;
use crate::language::{Entry, Step, read_entry, send_steps};
use crate::mission::{Procedure, mission, packets};

/// The procedures of the mission.
pub fn procedures() -> &'static [Procedure] {
    &mission().procedures
}

impl Procedure {
    /// The steps, or what is wrong with the script.
    pub fn steps(&self) -> Result<Vec<Step>, String> {
        match read_entry(self.script, None)? {
            Entry::Command(request) => Ok(send_steps(request)),
            Entry::Queue(steps) => Ok(steps),
            _ => Err("A procedure is a list of steps".into()),
        }
    }

    /// Whether the packet standard in use can prove that a command worked.
    /// Without completion reports, a pass rests on the values that are checked.
    pub fn proves_completion() -> bool {
        packets().capabilities().stages.contains(&crate::proto::Stage::Completed)
    }
}

#[derive(Clone, PartialEq, Debug)]
pub struct ProcedureRun {
    /// Position in [`procedures`].
    pub procedure: usize,
    pub queue: QueueRun,
}

impl ProcedureRun {
    pub fn new(procedure: usize, now: f64) -> Result<Self, String> {
        let definition = procedures().get(procedure).ok_or("No such procedure")?;
        Ok(ProcedureRun { procedure, queue: QueueRun::new(definition.name.into(), definition.steps()?, now) })
    }

    pub fn definition(&self) -> Option<&'static Procedure> {
        procedures().get(self.procedure)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mission::use_standard;
    use crate::proto::Standard;

    #[test]
    fn every_procedure_can_be_read_in_every_standard() {
        for standard in Standard::ALL {
            use_standard(standard);
            for procedure in procedures() {
                assert!(procedure.steps().is_ok_and(|s| s.len() > 1), "{}", procedure.id);
            }
        }
        assert!(ProcedureRun::new(99, 0.0).is_err());
    }
}
