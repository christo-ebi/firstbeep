//! Under which numbers tests, procedures and runsheets are found in the recording.
//! The rest of the app knows them by the moment they began.

use firstbeep_core::bounded::Bounded;
use firstbeep_core::limits::FINISHED_RUNS;
use firstbeep_core::run::TestLine;
use firstbeep_link::record::seconds;
use firstbeep_link::{Record, RecordKind};

/// When each began, and the number of the first record that was seen of it.
pub(super) struct Numbers(Bounded<(f64, u64)>);

impl Default for Numbers {
    fn default() -> Numbers {
        // As many as the lists can show: tests, and runs of the other kinds.
        Numbers(Bounded::new(2 * FINISHED_RUNS))
    }
}

impl Numbers {
    pub(super) fn take(&mut self, record: &Record) {
        let Some(started) = beginning(record) else { return };
        // Older records can come later than newer ones.
        let known = self.0.iter_mut().find(|(t, _)| *t == started).map(|(_, number)| {
            *number = record.id.min(*number);
        });
        if known.is_none() {
            self.0.push((started, record.id));
        }
    }

    pub(super) fn find(&self, started: f64) -> Option<u64> {
        self.0.iter().rev().find(|(t, _)| *t == started).map(|(_, number)| *number)
    }
}

/// When the test or run began that a record tells of.
fn beginning(record: &Record) -> Option<f64> {
    match record.kind {
        RecordKind::Test => {
            matches!(TestLine::read(&record.bytes)?, TestLine::Started { .. }).then(|| seconds(record.t))
        }
        // Not read as a whole, because the mission may not be known yet. Its third
        // line begins with `state` and this time.
        RecordKind::Run => {
            let text = String::from_utf8_lossy(&record.bytes);
            text.lines().nth(2)?.strip_prefix("state\t")?.split('\t').next()?.parse().ok()
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use firstbeep_core::run::{ProcedureRun, Run, Task};

    use super::*;

    #[test]
    fn a_run_is_known_by_its_first_record() {
        let mut numbers = Numbers::default();
        let mut tell = |id, kind, bytes| numbers.take(&Record { id, t: 1_500_000_000, kind, bytes });
        let begin = TestLine::Started { file: "a".into(), name: "b".into(), about: String::new(), by: String::new() };
        tell(3, RecordKind::Test, begin.to_bytes());
        tell(4, RecordKind::Test, TestLine::Answered(true).to_bytes());
        let run = Run::new("Ann".into(), Task::Procedure(ProcedureRun::new(0, 7.25).unwrap()));
        tell(5, RecordKind::Run, run.to_text().into_bytes());
        tell(6, RecordKind::Run, run.to_text().into_bytes());
        tell(5, RecordKind::Run, run.to_text().into_bytes());
        tell(7, RecordKind::Run, b"alert\tEPS.BUS_V < 27\t26".to_vec());
        assert_eq!([1.5, 7.25, 9.0].map(|t| numbers.find(t)), [Some(3), Some(5), None]);
    }
}
