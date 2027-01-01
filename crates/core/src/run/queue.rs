use crate::ground::{Ground, Outcome};
use crate::language::Step;
use crate::mission::Subsystem;

#[derive(Clone, PartialEq, Debug)]
pub struct StepResult {
    pub ok: bool,
    pub t: f64,
    pub note: String,
}

/// Runs steps one at a time and stops at the first one that fails.
#[derive(Clone, PartialEq, Debug)]
pub struct QueueRun {
    pub text: String,
    /// Short names in the text are of this subsystem.
    pub subsystem: Option<Subsystem>,
    pub steps: Vec<Step>,
    /// One per step done so far.
    pub results: Vec<StepResult>,
    pub started: f64,
    /// When the current step began.
    pub step_started: f64,
    /// Whether everything passed, once it is over.
    pub finished: Option<bool>,
    pub was_stopped: bool,
    /// Command whose reports the next step waits for.
    sent: Option<u32>,
}

impl QueueRun {
    pub fn new(text: String, steps: Vec<Step>, now: f64) -> Self {
        QueueRun {
            text,
            subsystem: None,
            steps,
            results: vec![],
            started: now,
            step_started: now,
            finished: None,
            was_stopped: false,
            sent: None,
        }
    }

    pub fn is_over(&self) -> bool {
        self.finished.is_some()
    }

    /// Ends the queue. Commands already sent are not undone.
    pub fn stop(&mut self) {
        if !self.is_over() {
            self.was_stopped = true;
            self.finished = Some(false);
        }
    }

    pub fn verdict(&self) -> String {
        let done = self.results.len();
        match self.finished {
            None => format!("Step {} of {}", done + 1, self.steps.len()),
            Some(true) => format!("Passed in {:.1} s", self.step_started - self.started),
            Some(false) if self.was_stopped => format!("Stopped after {done} of {} steps", self.steps.len()),
            Some(false) => format!("Failed at step {done}"),
        }
    }

    /// Carries out the current step as far as possible. True if it ended.
    pub fn poll(&mut self, ground: &mut Ground, now: f64) -> bool {
        if self.is_over() {
            return false;
        }
        let Some(step) = self.steps.get(self.results.len()) else {
            self.finished = Some(true);
            return true;
        };
        let waited = now - self.step_started;
        let result = match step {
            Step::Send(request) => {
                let id = ground.send(request.clone(), now);
                self.sent = Some(id);
                Some(sent_result(ground, id))
            }
            Step::Reports => self.sent.and_then(|id| report_result(ground, id)),
            Step::Wait(seconds) => (waited >= *seconds).then(|| (true, "Done".to_string())),
            Step::Expect(condition, within) => {
                // Only a value that arrived after this step began counts.
                let param = condition.param;
                match ground.history.newer_than(param, self.step_started) {
                    Some(value) if condition.holds(value) => {
                        Some((true, format!("{} after {waited:.1} s", param.text(value))))
                    }
                    _ if waited <= *within => None,
                    Some(value) => Some((false, format!("Still {} after {within:.0} s", param.text(value)))),
                    None => Some((false, format!("No value arrived in {within:.0} s"))),
                }
            }
        };
        let Some((ok, note)) = result else { return false };
        self.results.push(StepResult { ok, t: now, note });
        self.step_started = now;
        if !ok || self.results.len() == self.steps.len() {
            self.finished = Some(ok);
        }
        true
    }
}

/// A command can be stopped on the ground, for example by a wrong time tag.
fn sent_result(ground: &Ground, id: u32) -> (bool, String) {
    match ground.commands.get(id) {
        Some(sent) if sent.left_the_ground() => (true, format!("Sent as TC {}", sent.count)),
        Some(sent) => (false, sent.summary()),
        None => (false, "Not sent".into()),
    }
}

fn report_result(ground: &Ground, id: u32) -> Option<(bool, String)> {
    let Some(sent) = ground.commands.get(id) else { return Some((false, "No longer recorded".into())) };
    match sent.outcome {
        Outcome::Running => None,
        // Sent with fewer reports on purpose, so silence is expected.
        Outcome::Done | Outcome::Unconfirmed => Some((true, sent.summary())),
        Outcome::Failed | Outcome::TimedOut => Some((false, sent.summary())),
    }
}
