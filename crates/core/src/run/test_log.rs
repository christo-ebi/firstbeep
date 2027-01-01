//! What test scripts did. The server runs them and writes each step into the
//! session, so every screen can follow, and the evidence stays with the data.

use crate::bounded::Bounded;
use crate::limits;

/// How a test ended.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Verdict {
    Passed,
    /// Something was not as the test expects.
    Failed,
    /// A person stopped it.
    Stopped,
    /// The script itself has a mistake. This says nothing about the spacecraft.
    Broken,
    /// The server ended before the test did.
    Interrupted,
}

impl Verdict {
    const ALL: [Verdict; 5] =
        [Verdict::Passed, Verdict::Failed, Verdict::Stopped, Verdict::Broken, Verdict::Interrupted];

    pub fn label(self) -> &'static str {
        match self {
            Verdict::Passed => "Passed",
            Verdict::Failed => "Failed",
            Verdict::Stopped => "Stopped",
            Verdict::Broken => "Script mistake",
            Verdict::Interrupted => "Interrupted",
        }
    }
}

/// What a step showed. None where nothing was checked.
pub type Mark = Option<bool>;

/// One line of the log of a test.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum TestLine {
    Started {
        file: String,
        name: String,
        about: String,
        /// Who started it. Empty if that is not known.
        by: String,
    },
    /// `line` is the line of the script.
    Step {
        mark: Mark,
        line: u32,
        text: String,
        note: String,
    },
    /// A person has to say yes or no.
    Asked(String),
    Answered(bool),
    Ended {
        verdict: Verdict,
        note: String,
    },
}

impl TestLine {
    pub fn to_bytes(&self) -> Vec<u8> {
        let words = match self {
            TestLine::Started { file, name, about, by } => vec!["start", file, name, about, by],
            TestLine::Step { mark, line, text, note } => {
                let mark = mark.map_or("note", |ok| if ok { "ok" } else { "wrong" });
                return join(&["step", mark, &line.to_string(), text, note]);
            }
            TestLine::Asked(question) => vec!["ask", question],
            TestLine::Answered(yes) => vec!["answer", if *yes { "yes" } else { "no" }],
            TestLine::Ended { verdict, note } => vec!["end", verdict.label(), note],
        };
        join(&words)
    }

    /// None for a line that a later version may have written.
    pub fn read(bytes: &[u8]) -> Option<TestLine> {
        let text = String::from_utf8_lossy(bytes);
        let words: Vec<&str> = text.split('\t').collect();
        Some(match words[..] {
            // Earlier versions did not say who.
            ["start", file, name, about] => started(file, name, about, ""),
            ["start", file, name, about, by] => started(file, name, about, by),
            ["step", mark, line, text, note] => {
                let mark = match mark {
                    "ok" => Some(true),
                    "wrong" => Some(false),
                    _ => None,
                };
                TestLine::Step { mark, line: line.parse().ok()?, text: text.into(), note: note.into() }
            }
            ["ask", question] => TestLine::Asked(question.into()),
            ["answer", answer] => TestLine::Answered(answer == "yes"),
            ["end", verdict, note] => {
                let verdict = Verdict::ALL.into_iter().find(|v| v.label() == verdict)?;
                TestLine::Ended { verdict, note: note.into() }
            }
            _ => return None,
        })
    }
}

fn started(file: &str, name: &str, about: &str, by: &str) -> TestLine {
    TestLine::Started { file: file.into(), name: name.into(), about: about.into(), by: by.into() }
}

fn join(words: &[&str]) -> Vec<u8> {
    let plain: Vec<String> = words.iter().map(|word| word.replace(['\t', '\n', '\r'], " ")).collect();
    plain.join("\t").into_bytes()
}

#[derive(Clone, PartialEq, Debug)]
pub struct TestStep {
    pub t: f64,
    pub mark: Mark,
    pub line: u32,
    pub text: String,
    pub note: String,
}

/// A test that is running or was run.
#[derive(Clone, PartialEq, Debug)]
pub struct TestRun {
    pub file: String,
    pub name: String,
    pub about: String,
    pub by: String,
    pub started: f64,
    pub steps: Vec<TestStep>,
    /// What a person is being asked.
    pub question: Option<String>,
    /// How it ended, when, and why.
    pub end: Option<(Verdict, f64, String)>,
}

/// All tests of a session, oldest first.
pub struct TestLog {
    runs: Bounded<TestRun>,
}

impl TestLog {
    pub(crate) fn new() -> TestLog {
        TestLog { runs: Bounded::new(limits::FINISHED_RUNS) }
    }

    pub fn iter(&self) -> impl DoubleEndedIterator<Item = &TestRun> {
        self.runs.iter()
    }

    /// The test that is running.
    pub fn running(&self) -> Option<&TestRun> {
        self.runs.iter().next_back().filter(|run| run.end.is_none())
    }

    pub fn take(&mut self, line: TestLine, t: f64) {
        if let TestLine::Started { file, name, about, by } = line {
            self.runs.push(TestRun { file, name, about, by, started: t, steps: vec![], question: None, end: None });
            return;
        }
        // A screen may have joined in the middle of a test.
        let Some(run) = self.runs.last_mut().filter(|run| run.end.is_none()) else { return };
        match line {
            TestLine::Step { mark, line, text, note } if run.steps.len() < limits::TEST_STEPS => {
                run.steps.push(TestStep { t, mark, line, text, note });
            }
            TestLine::Asked(question) => run.question = Some(question),
            TestLine::Answered(yes) => {
                let (text, note) = (run.question.take().unwrap_or_default(), if yes { "Yes" } else { "No" });
                run.steps.push(TestStep { t, mark: None, line: 0, text, note: note.into() });
            }
            TestLine::Ended { verdict, note } => (run.end, run.question) = (Some((verdict, t, note)), None),
            TestLine::Started { .. } | TestLine::Step { .. } => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn step(text: &str) -> TestLine {
        TestLine::Step { mark: Some(true), line: 7, text: text.into(), note: String::new() }
    }

    #[test]
    fn lines_read_back() {
        let started =
            TestLine::Started { file: "a.star".into(), name: "test_a".into(), about: String::new(), by: "ann".into() };
        let mut lines = vec![started, step("EPS.PING"), TestLine::Asked("Is it on?".into()), TestLine::Answered(false)];
        lines.push(TestLine::Step { mark: None, line: 1, text: "hello".into(), note: "x".into() });
        lines.extend(Verdict::ALL.map(|verdict| TestLine::Ended { verdict, note: "why".into() }));
        for line in lines {
            assert_eq!(TestLine::read(&line.to_bytes()), Some(line));
        }
        for nonsense in ["", "step\tok\tx\ta\tb", "end\tPerhaps\t", "start\ta"] {
            assert_eq!(TestLine::read(nonsense.as_bytes()), None, "{nonsense}");
        }
        // A text cannot pretend to be more than one word.
        assert_eq!(TestLine::read(&step("a\tb\nc").to_bytes()), Some(step("a b c")));
    }

    #[test]
    fn a_run_is_put_together_from_its_lines() {
        let mut log = TestLog::new();
        // Joined too late to know what this belongs to.
        log.take(step("lost"), 0.0);
        assert!(log.iter().next().is_none());
        log.take(
            TestLine::Started { file: "a.star".into(), name: "test_a".into(), about: "A".into(), by: String::new() },
            1.0,
        );
        log.take(TestLine::Asked("On?".into()), 2.0);
        assert_eq!(log.running().unwrap().question.as_deref(), Some("On?"));
        log.take(TestLine::Answered(true), 3.0);
        log.take(TestLine::Ended { verdict: Verdict::Passed, note: String::new() }, 4.0);
        log.take(step("too late"), 5.0);
        let run = log.iter().next().unwrap();
        assert_eq!((run.steps.len(), run.steps[0].note.as_str(), &run.question), (1, "Yes", &None));
        assert!(log.running().is_none() && run.end.as_ref().unwrap().0 == Verdict::Passed);
    }
}
