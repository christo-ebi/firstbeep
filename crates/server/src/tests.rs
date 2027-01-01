//! Starts test scripts. Each runs as a program of its own, `firstbeep-script`, so
//! that a script that goes wrong can end nothing but itself.
//!
//! The program is like a screen that nobody looks at: it gets the same records
//! and asks for commands the same way, through its input and output instead of a
//! WebSocket.

use std::io::{self, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;

use firstbeep_core::run::{TestLine, Verdict};
use firstbeep_link::Reader;
use firstbeep_link::protocol::records_message;
use firstbeep_link::record::now;
use firstbeep_link::web::{FromScreen, ToScreen};

use crate::hub::{Hub, Seat, WayIn};
use crate::sessions::Pages;

/// Records from before the test that it gets to see, in nanoseconds. In cFS, the
/// counters of commands have to be known before the first command.
const BEFORE: i64 = 5 * 60 * 1_000_000_000;

pub struct Tests {
    mission: PathBuf,
    /// The way to the test that is running. Only one runs at a time.
    running: Mutex<Option<WayIn>>,
    /// Held while scripts are listed, which starts a program. Anyone may ask, so
    /// there must not be many at once.
    listing: Mutex<()>,
}

impl Tests {
    pub fn new(mission: PathBuf) -> Tests {
        Tests { mission, running: Mutex::new(None), listing: Mutex::new(()) }
    }

    /// The mission file. Its scripts are next to it.
    pub fn mission(&self) -> &Path {
        &self.mission
    }

    fn lock(&self) -> MutexGuard<'_, Option<WayIn>> {
        self.running.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn is_running(&self) -> bool {
        self.lock().is_some()
    }

    /// Tells the running test something.
    pub fn tell(&self, message: &ToScreen) {
        if let Some(queue) = self.lock().as_ref().and_then(WayIn::upgrade) {
            let _ = queue.try_send(message.to_bytes().into());
        }
    }

    fn program(&self) -> Result<Command, String> {
        let own = std::env::current_exe().map_err(|e| e.to_string())?;
        let mut command = Command::new(own.with_file_name("firstbeep-script"));
        command.arg(&self.mission);
        Ok(command)
    }

    /// The scripts of the mission and their tests, as text.
    pub fn list(&self) -> Result<String, String> {
        let _one_at_a_time = self.listing.lock().unwrap_or_else(PoisonError::into_inner);
        let output = self.program()?.arg("--list").output().map_err(|e| format!("firstbeep-script: {e}"))?;
        if !output.status.success() {
            return Err(String::from_utf8_lossy(&output.stderr).into_owned());
        }
        Ok(String::from_utf8_lossy(&output.stdout).into_owned())
    }
}

/// Starts a test. What it does can be read in the session. `starter` is empty if
/// nobody knows who it was.
pub fn start(hub: &Arc<Hub>, file: &str, test: &str, starter: &str) -> Result<(), String> {
    let mut running = hub.tests.lock();
    if running.is_some() {
        return Err("Another test is running".into());
    }
    if let Some(running) = hub.desk.running() {
        return Err(format!("The {running} is running. Stop it first, or wait"));
    }
    if !hub.state().is_recording {
        return Err("Nothing is being recorded, so the test would leave no evidence".into());
    }
    let seat = hub.join().ok_or("There is no session yet")?;
    let mut program = hub.tests.program()?;
    // Its complaints go where those of the server go.
    let child = program.args([file, test]).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn();
    let mut child = child.map_err(|e| format!("firstbeep-script: {e}"))?;
    let (Some(input), Some(output)) = (child.stdin.take(), child.stdout.take()) else {
        return Err("firstbeep-script cannot be reached".into());
    };
    let way_in = seat.way_in.clone();
    *running = Some(way_in.clone());
    drop(running);
    {
        let hub = hub.clone();
        let feed = move || {
            // It ends when the test does, or the seat is taken away.
            let _ = feed(&hub, seat, input);
        };
        thread::Builder::new().name("to-test".into()).spawn(feed).map_err(|e| e.to_string())?;
    }
    let hub = hub.clone();
    let by = format!("test {file}:{test}");
    let by = if starter.is_empty() { by } else { format!("{starter}, {by}") };
    let starter = starter.to_string();
    let follow = move || {
        let has_ended = follow(&hub, &way_in, output, &starter, &by);
        let ending = wait(child);
        if !has_ended {
            let note = format!("The program that runs the test ended by itself ({ending})");
            *hub.tests.lock() = None;
            hub.test_line(&TestLine::Ended { verdict: Verdict::Broken, note });
        }
    };
    thread::Builder::new().name("from-test".into()).spawn(follow).map(|_| ()).map_err(|e| e.to_string())
}

fn wait(mut child: Child) -> String {
    child.wait().map_or_else(|e| e.to_string(), |status| status.to_string())
}

/// Gives the test what a screen would get: first what there was, then
/// everything as it comes.
fn feed(hub: &Hub, mut seat: Seat, mut input: ChildStdin) -> io::Result<()> {
    let reader = Reader::open(&seat.session).map_err(io::Error::other)?;
    let from = reader.id_before(now() - BEFORE).map_err(io::Error::other)?;
    let mut pages = Pages::new(reader, from, seat.last);
    loop {
        let records = pages.next().map_err(io::Error::other)?;
        if records.is_empty() {
            break;
        }
        input.write_all(&records_message(&records))?;
    }
    // Says that the past is over.
    input.write_all(&ToScreen::State(hub.state()).to_bytes())?;
    while let Some(message) = seat.messages.blocking_recv() {
        input.write_all(&message)?;
    }
    Ok(())
}

/// Does what the test asks for. True if it said how it ended.
fn follow(hub: &Hub, way_in: &WayIn, output: ChildStdout, starter: &str, by: &str) -> bool {
    let mut output = BufReader::new(output);
    let mut has_ended = false;
    while let Ok(message) = FromScreen::read_from(&mut output) {
        let (tag, result) = match message {
            FromScreen::Command { tag, line, .. } => (tag, hub.command(&line, by)),
            FromScreen::Raw { tag, bytes, .. } => (tag, hub.raw(bytes, by)),
            FromScreen::TestLine { bytes } => {
                if let Some(mut line) = TestLine::read(&bytes).filter(|_| !has_ended) {
                    // The script does not know this.
                    if let TestLine::Started { by, .. } = &mut line {
                        *by = starter.into();
                    }
                    has_ended = matches!(line, TestLine::Ended { .. });
                    if has_ended {
                        // Before anyone hears of it, so that the next can start.
                        *hub.tests.lock() = None;
                    }
                    hub.test_line(&line);
                }
                continue;
            }
            _ => continue,
        };
        if let Some(queue) = way_in.upgrade() {
            let _ = queue.try_send(ToScreen::Answer { tag, result }.to_bytes().into());
        }
    }
    has_ended
}
