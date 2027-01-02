//! `firstbeep-script`: runs one test of a script. The server starts it, and talks
//! to it through its input and output.
//!
//! It is a program of its own because scripts can do what nobody thought of. If
//! one ends its program, the server writes that into the session and goes on.

use std::collections::VecDeque;
use std::io::{self, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use firstbeep_core::ground::Ground;
use firstbeep_core::mission::{folder, install};
use firstbeep_core::proto::packet::split;
use firstbeep_core::run::TestLine;
use firstbeep_core::source::{Answer, Crossing, DataSource, Order, Received};
use firstbeep_link::record::{self, seconds};
use firstbeep_link::web::{FromScreen, ToScreen};
use firstbeep_link::{Record, RecordKind};
use firstbeep_script::{Host, Planned, Script, list, run};
use nix::sys::resource::{Resource, setrlimit};

const USAGE: &str = "\
Started by firstbeep-server:
  firstbeep-script <mission.kdl> <script> <test>
  firstbeep-script <mission.kdl> --list";
/// Memory it may use. Scripts need little.
const MEMORY: u64 = 1 << 30;
const START_WITHIN: Duration = Duration::from_secs(20);

fn main() -> ExitCode {
    let words: Vec<String> = std::env::args().skip(1).collect();
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    let _ = setrlimit(Resource::RLIMIT_AS, MEMORY, MEMORY);
    let result = match words[..] {
        [mission, "--list"] => {
            list(&scripts(mission)).iter().for_each(|script| print!("{}", describe(script)));
            Ok(())
        }
        [mission, script, test] => run_test(mission, script, test),
        _ => Err(USAGE.into()),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(problem) => {
            eprintln!("firstbeep-script: {problem}");
            ExitCode::FAILURE
        }
    }
}

/// Scripts are next to the mission file.
fn scripts(mission: &str) -> PathBuf {
    folder::beside(Path::new(mission), folder::TESTS)
}

/// Lines for the script and for each of its tests, with tabs between the cells.
/// The steps and the lines of a test follow it. `after` ends the script.
fn describe(script: &Script) -> String {
    let plain = |text: &str| text.replace('\t', "    ").replace(['\n', '\r'], " ");
    let step = |step: &Planned| {
        let Planned { depth, line, kind, text, note } = step;
        format!("step\t{depth}\t{line}\t{kind}\t{}\t{}\n", plain(text), plain(note))
    };
    let kind = if script.is_critical { "critical" } else { "" };
    let problem = script.problem.as_deref().unwrap_or_default();
    let mut all = format!("script\t{}\t{kind}\t{}\n", plain(&script.file), plain(problem));
    all += &format!("about\t{}\n", plain(&script.about));
    for test in &script.tests {
        all += &format!("test\t{}\t{}\n", plain(&test.name), plain(&test.about));
        all.extend(test.steps.iter().map(step));
        all.extend(
            test.lines.iter().zip(test.first_line..).map(|(text, line)| format!("line\t{line}\t{}\n", plain(text))),
        );
    }
    all += "after\n";
    all.extend(script.after.iter().map(step));
    all
}

fn run_test(mission: &str, script: &str, test: &str) -> Result<(), String> {
    install(folder::Files::read(Path::new(mission))?.load()?);
    let link = Link::default();
    let reading = link.clone();
    let listen = move || reading.listen();
    thread::Builder::new().name("listen".into()).spawn(listen).map_err(|e| e.to_string())?;

    // First what happened before. Its packets are not waited for.
    let begin = Instant::now();
    while !link.lock().is_live {
        if link.lock().has_ended || begin.elapsed() > START_WITHIN {
            return Err("the server says nothing".into());
        }
        thread::sleep(PAUSE);
    }
    let start = link.lock().inbox.front().map_or(now(), |first| first.t).floor();
    let mut ground = Ground::new(Box::new(link.clone()), start);
    ground.poll(now());
    run(&scripts(mission), script, test, ground, Box::new(link)).map(|_| ())
}

fn now() -> f64 {
    seconds(record::now())
}

/// How long a test may go on without a server, to end by itself.
const GRACE: Duration = Duration::from_secs(2);
const PAUSE: Duration = Duration::from_millis(10);

/// The connection to the server.
#[derive(Clone, Default)]
struct Link(Arc<Mutex<Shared>>);

#[derive(Default)]
struct Shared {
    inbox: VecDeque<Received>,
    answers: Vec<Answer>,
    /// Everything from before has arrived.
    is_live: bool,
    has_recorder: bool,
    has_ended: bool,
    is_stopped: bool,
    said: Option<bool>,
}

impl Link {
    fn lock(&self) -> MutexGuard<'_, Shared> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Takes in what the server says, until it is gone.
    fn listen(&self) {
        let mut input = BufReader::new(io::stdin());
        while let Ok(message) = ToScreen::read_from(&mut input) {
            let mut shared = self.lock();
            match message {
                ToScreen::Records(records) => records.into_iter().for_each(|record| shared.receive(record)),
                ToScreen::State(state) => (shared.is_live, shared.has_recorder) = (true, state.has_recorder),
                ToScreen::Answer { tag, result } => shared.answers.push(Answer { id: tag as u32, result }),
                // Once to stop the test, twice to stop tidying up as well.
                ToScreen::StopTest => shared.is_stopped = true,
                ToScreen::AnswerTest { yes } => shared.said = Some(yes),
                ToScreen::Welcome(_)
                | ToScreen::Pong { .. }
                | ToScreen::Older(_)
                | ToScreen::Skipped(_)
                | ToScreen::Problem(_)
                | ToScreen::Bench(_)
                | ToScreen::RunsheetsChanged
                | ToScreen::Alerts(_)
                | ToScreen::Control(_)
                | ToScreen::Interfaces(_) => {}
            }
        }
        self.lock().has_ended = true;
        // A test that asks for something is told. One that only calculates never asks, and
        // would go on for ever without anybody to hear of it.
        thread::sleep(GRACE);
        std::process::exit(1);
    }

    fn say(&self, message: &FromScreen) {
        let mut output = io::stdout().lock();
        // If the server is gone, `problem` tells.
        let _ = output.write_all(&message.to_bytes()).and_then(|()| output.flush());
    }
}

impl Shared {
    fn receive(&mut self, record: Record) {
        let t = seconds(record.t);
        let what = match record.kind {
            RecordKind::Telemetry => Crossing::Telemetry,
            RecordKind::Command => Crossing::Command,
            RecordKind::Note | RecordKind::Test | RecordKind::Run | RecordKind::By => return,
        };
        if what == Crossing::Command {
            return self.inbox.push_back(Received { t, what, bytes: record.bytes });
        }
        self.inbox.extend(split(&record.bytes).map(|packet| Received { t, what, bytes: packet.to_vec() }));
    }
}

impl DataSource for Link {
    fn send(&mut self, _packet: &[u8], _now: f64) {
        // Never called: everything is ordered from the server.
    }

    fn receive(&mut self, _now: f64) -> Vec<Received> {
        self.lock().inbox.drain(..).collect()
    }

    fn order(&mut self, id: u32, order: Order) -> bool {
        let tag = id.into();
        self.say(&match order {
            Order::Command(line) => FromScreen::Command { tag, at: 0, line },
            Order::Raw(bytes) => FromScreen::Raw { tag, at: 0, bytes },
            Order::Note(bytes) => FromScreen::Note { bytes },
        });
        true
    }

    fn answers(&mut self) -> Vec<Answer> {
        std::mem::take(&mut self.lock().answers)
    }
}

impl Host for Link {
    fn now(&self) -> f64 {
        now()
    }

    fn pause(&self) {
        thread::sleep(PAUSE);
    }

    fn tell(&self, line: TestLine) {
        self.say(&FromScreen::TestLine { bytes: line.to_bytes() });
    }

    fn take_stop(&self) -> bool {
        std::mem::take(&mut self.lock().is_stopped)
    }

    fn answer(&self) -> Option<bool> {
        self.lock().said.take()
    }

    fn problem(&self) -> Option<String> {
        let shared = self.lock();
        match (shared.has_ended, shared.has_recorder) {
            (true, _) => Some("The connection to the server ended".into()),
            (_, false) => Some("The recorder is not running".into()),
            _ => None,
        }
    }
}
