//! Runs test scripts as far as a browser can. The real server starts a program
//! that carries out the script itself. Here only the list of its steps is there,
//! which that program has written: `firstbeep-script --list`. So scripts without
//! loops and calculations work, and the demo's scripts are like that.

use firstbeep_core::ground::{Ground, Outcome, SentCommand};
use firstbeep_core::language::find_param;
use firstbeep_core::mission::Param;
use firstbeep_core::proto::PrimaryHeader;
use firstbeep_core::run::{TestLine, Verdict};

/// Seconds that something may take, unless the script says otherwise.
const WITHIN: f64 = 10.0;

#[derive(Clone, Debug)]
struct Step {
    depth: usize,
    line: u32,
    kind: String,
    text: String,
    note: String,
}

/// What a step waits for.
enum Wait {
    Nothing,
    /// The command with this sequence count has to be completed.
    Command(u16),
    Until(f64),
}

pub struct Trial {
    steps: Vec<Step>,
    /// Where the steps begin that tidy up.
    after: usize,
    at: usize,
    wait: Wait,
    /// Values that were read, and their names in the script.
    kept: Vec<(String, f64)>,
    /// None while nothing is wrong.
    verdict: Option<(Verdict, String)>,
    has_ended: bool,
}

/// What a trial wants next.
pub enum Wish {
    Tell(TestLine),
    Send(String),
    End,
}

/// The steps that belong to a line such as `test` or `after`.
fn steps<'a>(lines: impl Iterator<Item = &'a str>) -> Vec<Step> {
    let cells = lines.map(|line| line.split('\t').collect::<Vec<_>>());
    let of_this = cells.skip(1).take_while(|cells| matches!(cells.first(), Some(&("step" | "line"))));
    let read = |cells: Vec<&str>| match cells[..] {
        ["step", depth, line, kind, text, note] => Some(Step {
            depth: depth.parse().ok()?,
            line: line.parse().ok()?,
            kind: kind.into(),
            text: text.into(),
            note: note.into(),
        }),
        _ => None,
    };
    of_this.filter_map(read).collect()
}

impl Trial {
    /// A test from the list, and the line that says that it has begun.
    pub fn new(list: &str, file: &str, name: &str, by: &str) -> Result<(Trial, TestLine), String> {
        let missing = || format!("{file} has no test {name}");
        let of_file: Vec<&str> =
            list.lines().skip_while(|line| !line.starts_with(&format!("script\t{file}\t"))).collect();
        let end =
            of_file.iter().skip(1).position(|line| line.starts_with("script\t")).map_or(of_file.len(), |at| at + 1);
        let of_file = of_file.get(..end).unwrap_or_default();
        let begin = |start: &str| of_file.iter().position(|line| line.starts_with(start));
        let from = |at: usize| steps(of_file.iter().skip(at).copied());
        let at = begin(&format!("test\t{name}\t")).ok_or_else(missing)?;
        let about = of_file.get(at).and_then(|line| line.split('\t').nth(2)).unwrap_or_default();
        let mut all = from(at);
        let after = all.len();
        all.extend(begin("after").map(from).unwrap_or_default());
        let trial =
            Trial { steps: all, after, at: 0, wait: Wait::Nothing, kept: vec![], verdict: None, has_ended: false };
        let started = TestLine::Started { file: file.into(), name: name.into(), about: about.into(), by: by.into() };
        Ok((trial, started))
    }

    /// Goes over to tidying up, or ends that too.
    pub fn stop(&mut self) {
        self.end(Verdict::Stopped, "Stopped by a person".into());
    }

    fn end(&mut self, verdict: Verdict, note: String) {
        let is_tidying = self.at >= self.after;
        self.verdict.get_or_insert((verdict, note));
        self.at = if is_tidying { self.steps.len() } else { self.after };
        self.wait = Wait::Nothing;
    }

    /// The bytes of a command that it wanted, or why it was not sent.
    pub fn was_sent(&mut self, result: Result<Vec<u8>, String>) -> Option<TestLine> {
        match result {
            Ok(packet) => {
                self.wait = Wait::Command(PrimaryHeader::read(&packet).map_or(0, |header| header.count));
                None
            }
            Err(why) => Some(self.finish(Err(why))),
        }
    }

    /// Ends the present step, and with it the test if something was wrong.
    fn finish(&mut self, result: Result<String, String>) -> TestLine {
        let Some(step) = self.steps.get(self.at).cloned() else {
            return TestLine::Ended { verdict: Verdict::Broken, note: String::new() };
        };
        let (is_ok, note) = result.map_or_else(|why| (false, why), |note| (true, note));
        self.at += 1;
        self.wait = Wait::Nothing;
        if !is_ok {
            self.at -= 1;
            self.end(Verdict::Failed, format!("Line {}: {}. {note}", step.line, step.text));
        }
        TestLine::Step { mark: Some(is_ok), line: step.line, text: step.text, note }
    }

    /// Goes on as far as possible. Called until it wants nothing more.
    pub fn poll(&mut self, ground: &Ground, now: f64) -> Option<Wish> {
        if self.has_ended {
            return Some(Wish::End);
        }
        let Some(step) = self.steps.get(self.at).cloned() else {
            self.has_ended = true;
            let (verdict, note) = self.verdict.take().unwrap_or((Verdict::Passed, String::new()));
            return Some(Wish::Tell(TestLine::Ended { verdict, note }));
        };
        let words = step.text.split_once(' ').map_or("", |(_, rest)| rest);
        match step.kind.as_str() {
            "tm" => Some(Wish::Tell(self.read(words, &step, ground))),
            "send" => self.send(words, ground),
            "expect" => self.expect(words, &step, ground, now),
            "wait" => self.pause(words, now),
            "if" => {
                let is_so =
                    words.split_once(" is ").is_some_and(|(param, state)| text_of(param, ground) == Some(state.into()));
                self.at += 1;
                while !is_so && self.steps.get(self.at).is_some_and(|inner| inner.depth > step.depth) {
                    self.at += 1;
                }
                self.poll(ground, now)
            }
            _ => Some(Wish::Tell(self.finish(Err("Only the real server can do this".into())))),
        }
    }

    fn read(&mut self, name: &str, step: &Step, ground: &Ground) -> TestLine {
        let value = find_param(name, None).ok().map(|param| (param, ground.history.latest(param)));
        match value.filter(|(_, value)| !value.is_nan()) {
            Some((param, value)) => {
                self.kept.extend(step.note.strip_prefix("kept as ").map(|name| (name.into(), value)));
                self.finish(Ok(param.text(value)))
            }
            None => self.finish(Err("There is no value".into())),
        }
    }

    fn send(&mut self, line: &str, ground: &Ground) -> Option<Wish> {
        let Wait::Command(count) = self.wait else { return Some(Wish::Send(line.into())) };
        let sent = ground.commands.iter().rev().find(|sent| sent.count == count)?;
        let result = judge(sent)?;
        Some(Wish::Tell(self.finish(result)))
    }

    fn pause(&mut self, words: &str, now: f64) -> Option<Wish> {
        let seconds = words.trim_end_matches(" s").parse().unwrap_or(0.0);
        match self.wait {
            Wait::Until(t) if now >= t => Some(Wish::Tell(self.finish(Ok(String::new())))),
            Wait::Until(_) => None,
            _ => {
                self.wait = Wait::Until(now + seconds);
                None
            }
        }
    }

    fn expect(&mut self, words: &str, step: &Step, ground: &Ground, now: f64) -> Option<Wish> {
        let seconds = step.note.strip_prefix("within ").and_then(|s| s.trim_end_matches(" s").parse().ok());
        let Wait::Until(until) = self.wait else {
            self.wait = Wait::Until(now + seconds.unwrap_or(WITHIN));
            return None;
        };
        let Some((name, wishes)) = words.split_once(' ') else {
            return Some(Wish::Tell(self.finish(Err("This cannot be read".into()))));
        };
        let shown = text_of(name, ground).unwrap_or_else(|| "no value".into());
        if wishes.split(" and ").all(|wish| self.holds(name, wish, ground)) {
            return Some(Wish::Tell(self.finish(Ok(shown))));
        }
        (now >= until).then(|| Wish::Tell(self.finish(Err(format!("It was {shown}")))))
    }

    /// Such as `above before + 0.2` or `equal to ON`.
    fn holds(&self, name: &str, wish: &str, ground: &Ground) -> bool {
        let Ok(param) = find_param(name, None) else { return false };
        let value = ground.history.latest(param);
        let (word, limit) = wish.split_once(' ').unwrap_or((wish, ""));
        match word {
            "equal" => text_of(name, ground).as_deref() == limit.strip_prefix("to "),
            "above" => self.number(limit).is_some_and(|limit| value > limit),
            "below" => self.number(limit).is_some_and(|limit| value < limit),
            _ => false,
        }
    }

    /// A number, a name of the script, or both with a sign between them.
    fn number(&self, text: &str) -> Option<f64> {
        let one = |word: &str| {
            let word = word.trim();
            word.parse().ok().or_else(|| self.kept.iter().find(|(name, _)| name == word).map(|(_, value)| *value))
        };
        let added = text.split_once(" + ").and_then(|(a, b)| Some(one(a)? + one(b)?));
        let taken = || text.split_once(" - ").and_then(|(a, b)| Some(one(a)? - one(b)?));
        added.or_else(taken).or_else(|| one(text))
    }
}

/// None while it is not known.
fn judge(sent: &SentCommand) -> Option<Result<String, String>> {
    match sent.outcome {
        Outcome::Running => None,
        Outcome::Done | Outcome::Unconfirmed => Some(Ok(sent.summary())),
        Outcome::Failed | Outcome::TimedOut => Some(Err(sent.summary())),
    }
}

fn text_of(name: &str, ground: &Ground) -> Option<String> {
    let param: Param = find_param(name, None).ok()?;
    let value = ground.history.latest(param);
    let text = if param.states.is_empty() { param.text(value) } else { param.states.get(value as usize)?.to_string() };
    (!value.is_nan()).then_some(text)
}
