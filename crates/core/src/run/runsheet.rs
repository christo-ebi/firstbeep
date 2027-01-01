use super::QueueRun;
use crate::format;
use crate::ground::Ground;
use crate::language::{Line, Runsheet, read_line};
use crate::mission::Param;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Phase {
    Running,
    /// Between lines, waiting for the user.
    Paused,
    AtHold,
    Failed,
    Done,
    Stopped,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mark {
    Ok,
    Failed,
    Skipped,
}

#[derive(Clone, PartialEq, Debug)]
pub struct LineResult {
    pub mark: Mark,
    pub t: f64,
    pub note: String,
}

#[derive(Clone, PartialEq, Debug)]
pub(super) struct RunLine {
    pub text: String,
    pub line: Line,
    /// Takes part in this run. The others are left alone.
    pub is_chosen: bool,
    pub result: Option<LineResult>,
}

impl RunLine {
    fn does_something(&self) -> bool {
        self.is_chosen && self.line != Line::Comment
    }
}

/// A runsheet being run, or its record afterwards.
#[derive(Clone, PartialEq, Debug)]
pub struct RunsheetRun {
    /// Where the runsheet is kept, such as the name of its file.
    pub sheet: String,
    pub name: String,
    pub(super) lines: Vec<RunLine>,
    /// Line being run, or the next one.
    pub at: usize,
    pub phase: Phase,
    pub started: f64,
    pub ended: Option<f64>,
    /// Pause after the current line.
    pub is_single: bool,
    line_started: f64,
    active: Option<QueueRun>,
    /// The same, for a run that is only looked at.
    is_active: bool,
}

impl RunsheetRun {
    /// Runs only the lines in `chosen`, in the order they are written.
    pub fn new(key: String, sheet: &Runsheet, chosen: &[usize], is_single: bool, now: f64) -> Result<Self, String> {
        let mut lines = vec![];
        for (i, text) in sheet.lines.iter().enumerate() {
            let is_chosen = chosen.contains(&i);
            let line = match read_line(text) {
                Ok(line) => line,
                // Mistakes elsewhere do not matter when only some lines are run.
                Err(_) if !is_chosen => Line::Comment,
                Err(mistake) => return Err(format!("Line {}: {mistake}", i + 1)),
            };
            lines.push(RunLine { text: text.clone(), line, is_chosen, result: None });
        }
        let at = lines.iter().position(RunLine::does_something).ok_or("Nothing to run")?;
        Ok(RunsheetRun {
            sheet: key,
            name: sheet.name.clone(),
            lines,
            at,
            phase: Phase::Running,
            started: now,
            ended: None,
            is_single,
            line_started: now,
            active: None,
            is_active: false,
        })
    }

    /// A run that goes on elsewhere, or is over. It can be looked at.
    pub(super) fn from_record(
        (sheet, name): (String, String),
        lines: Vec<RunLine>,
        at: usize,
        phase: Phase,
        (started, ended): (f64, Option<f64>),
        (is_single, is_active): (bool, bool),
    ) -> Self {
        let line_started = started;
        RunsheetRun { sheet, name, lines, at, phase, started, ended, is_single, line_started, active: None, is_active }
    }

    /// The present line has begun and is not done yet.
    pub(super) fn is_active(&self) -> bool {
        self.active.is_some() || self.is_active
    }

    /// The lines as they were when the run began.
    pub fn texts(&self) -> impl Iterator<Item = &str> {
        self.lines.iter().map(|l| l.text.as_str())
    }

    /// Share of the chosen lines that are done, from 0 to 1.
    pub fn progress(&self) -> f64 {
        let chosen = self.lines.iter().filter(|l| l.does_something()).count();
        self.results().count() as f64 / chosen.max(1) as f64
    }

    /// Waits before the next line instead of running it.
    pub fn pause(&mut self) {
        if self.phase == Phase::Running && self.active.is_none() {
            self.phase = Phase::Paused;
        } else {
            self.is_single = true;
        }
    }

    pub fn result(&self, line: usize) -> Option<&LineResult> {
        self.lines.get(line)?.result.as_ref()
    }

    /// Whether a line was chosen for this run and does something.
    pub fn takes_part(&self, line: usize) -> bool {
        self.lines.get(line).is_some_and(RunLine::does_something)
    }

    fn results(&self) -> impl Iterator<Item = &LineResult> {
        self.lines.iter().filter_map(|l| l.result.as_ref())
    }

    pub fn is_over(&self) -> bool {
        matches!(self.phase, Phase::Done | Phase::Stopped)
    }

    /// A person has to decide something.
    pub fn is_waiting(&self) -> bool {
        matches!(self.phase, Phase::Paused | Phase::AtHold | Phase::Failed)
    }

    /// Everything that was run passed.
    pub fn is_clean(&self) -> bool {
        self.phase == Phase::Done && self.results().all(|r| r.mark == Mark::Ok)
    }

    /// Whether going on would send a critical command: any of the remaining
    /// lines, or only the next one when stepping.
    pub fn is_critical_ahead(&self, is_single: bool) -> bool {
        let from = self.at + usize::from(self.phase == Phase::AtHold);
        let count = if is_single { 1 } else { usize::MAX };
        let ahead = self.lines.iter().skip(from).filter(|l| l.does_something()).take(count);
        ahead.into_iter().any(|l| l.line.is_critical())
    }

    /// Moves to the next line that takes part.
    fn advance(&mut self, now: f64) {
        self.line_started = now;
        let next = self.lines.iter().enumerate().skip(self.at + 1).find(|(_, l)| l.does_something());
        match next.map(|(i, _)| i) {
            Some(next) => self.at = next,
            None => {
                self.phase = Phase::Done;
                self.ended = Some(now);
            }
        }
    }

    /// Records the current line and goes on, or pauses when stepping.
    fn finish_line(&mut self, note: String, now: f64) {
        self.record(Mark::Ok, note, now);
        self.advance(now);
        if self.is_single && self.phase == Phase::Running {
            self.phase = Phase::Paused;
        }
    }

    fn record(&mut self, mark: Mark, note: String, now: f64) {
        if let Some(line) = self.lines.get_mut(self.at) {
            line.result = Some(LineResult { mark, t: now, note });
        }
    }

    /// Goes on from a pause, a hold point or a failure (which is retried).
    pub fn resume(&mut self, is_single: bool, now: f64) {
        if !self.is_waiting() {
            return;
        }
        let was_held = self.phase == Phase::AtHold;
        self.phase = Phase::Running;
        self.line_started = now;
        if was_held {
            // The press that releases the hold also covers the next line.
            self.record(Mark::Ok, "Continued".into(), now);
            self.advance(now);
        }
        self.is_single = is_single;
    }

    /// Leaves out the line that failed, is held or is next.
    pub fn skip(&mut self, now: f64) {
        if !self.is_waiting() {
            return;
        }
        let failure = self.result(self.at).filter(|_| self.phase == Phase::Failed);
        let note = failure.map_or("Skipped".into(), |r| format!("Skipped after failing: {}", r.note));
        self.record(Mark::Skipped, note, now);
        self.phase = Phase::Paused;
        self.advance(now);
    }

    pub fn stop(&mut self, now: f64) {
        if !self.is_over() {
            self.phase = Phase::Stopped;
            (self.active, self.is_active) = (None, false);
            self.ended = Some(now);
        }
    }

    /// Carries out lines until one has to wait. True if anything changed.
    pub fn poll(&mut self, ground: &mut Ground, now: f64) -> bool {
        let mut changed = false;
        while self.phase == Phase::Running {
            let Some(line) = self.lines.get(self.at).map(|l| l.line.clone()) else {
                self.stop(now);
                return true;
            };
            match line {
                Line::Comment => self.advance(now),
                Line::Hold(_) => self.phase = Phase::AtHold,
                Line::Note(text) => {
                    ground.note(text, None, now);
                    self.finish_line("Added".into(), now);
                }
                Line::Watch(params) => {
                    // Waits for a sample taken after this line began.
                    if ground.history.last_t() < self.line_started {
                        return changed;
                    }
                    let values: Vec<String> = params.iter().map(|p| observed(ground, *p)).collect();
                    self.finish_line(values.join("; "), now);
                }
                Line::Steps(steps) => {
                    let text = self.lines.get(self.at).map(|l| l.text.clone()).unwrap_or_default();
                    let queue = self.active.get_or_insert_with(|| QueueRun::new(text, steps, now));
                    let moved = queue.poll(ground, now);
                    let Some(ok) = queue.finished else { return changed || moved };
                    let note = queue.results.last().map(|r| r.note.clone()).unwrap_or_default();
                    self.active = None;
                    if ok {
                        self.finish_line(note, now);
                    } else {
                        self.record(Mark::Failed, note, now);
                        self.phase = Phase::Failed;
                    }
                }
            }
            changed = true;
        }
        changed
    }

    pub fn status(&self) -> String {
        let (line, count) = (self.at + 1, self.lines.len());
        match self.phase {
            Phase::Running if self.is_single && self.is_active() => {
                format!("Running line {line} of {count}, then pausing")
            }
            Phase::Running => format!("Running line {line} of {count}"),
            Phase::Paused => format!("Paused before line {line} of {count}"),
            Phase::AtHold => match self.lines.get(self.at).map(|l| &l.line) {
                Some(Line::Hold(text)) if !text.is_empty() => format!("Hold: {text}"),
                _ => format!("Hold at line {line} of {count}"),
            },
            Phase::Failed => format!("Line {line} failed"),
            Phase::Stopped => format!("Stopped at line {} of {count}", line.min(count)),
            Phase::Done => {
                let skipped = self.results().filter(|r| r.mark == Mark::Skipped).count();
                let chosen = self.lines.iter().filter(|l| l.does_something()).count();
                match (skipped, chosen) {
                    (0, 1) if count > 1 => format!("Line {line} completed"),
                    (0, _) => "Completed".into(),
                    _ => format!("Completed with {skipped} skipped"),
                }
            }
        }
    }

    /// Plain text record of the run.
    pub fn report(&self) -> String {
        let ended = self.ended.map_or("-".into(), format::clock_ms);
        let mut text = format!(
            "Runsheet: {}\nStarted: {} UTC\nEnded: {ended} UTC\nResult: {}\n\n",
            self.name,
            format::clock_ms(self.started),
            self.status()
        );
        for (i, line) in self.lines.iter().enumerate() {
            let (mark, time, note) = match &line.result {
                Some(r) => (mark_word(r.mark), format::clock_ms(r.t), format!("  ->  {}", r.note)),
                None if line.text.starts_with('#') => ("", String::new(), String::new()),
                None if !line.is_chosen => ("NOT CHOSEN", String::new(), String::new()),
                None => ("NOT RUN", String::new(), String::new()),
            };
            let row = format!("{:>3}  {mark:<10} {time:<13} {}{note}", i + 1, line.text);
            text.push_str(row.trim_end());
            text.push('\n');
        }
        text
    }
}

fn mark_word(mark: Mark) -> &'static str {
    match mark {
        Mark::Ok => "OK",
        Mark::Failed => "FAILED",
        Mark::Skipped => "SKIPPED",
    }
}

/// The value now, and before the last commands if they changed it.
fn observed(ground: &Ground, param: Param) -> String {
    let value = ground.history.latest(param);
    let now = if value.is_nan() { "no data".into() } else { param.text(value) };
    let change = ground.effect_on(param).filter(|e| e.after.is_some());
    let before = change.map(|e| format!(", was {}", param.text(e.from))).unwrap_or_default();
    format!("{} {now}{before}", param.name)
}
