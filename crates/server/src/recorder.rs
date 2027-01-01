//! Talks to the recorder on a thread of its own, and connects again whenever it
//! is gone.

use std::io;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread;
use std::time::Duration;

use firstbeep_core::mission::folder::BENCH;
use firstbeep_core::run::{TestLine, Verdict};
use firstbeep_link::protocol::{Notice, Request, VERSION};
use firstbeep_link::{Reader, RecordKind};

use crate::hub::Hub;

const TRY_AGAIN: Duration = Duration::from_millis(200);
/// Records that are searched for the last command.
const LOOK_BACK: u64 = 200_000;

pub fn start(hub: Arc<Hub>, socket: PathBuf) -> Result<(), String> {
    let run = move || {
        let mut is_first = true;
        let mut last_problem = String::new();
        loop {
            let result = talk(&hub, &socket, &mut is_first);
            hub.disconnected();
            let problem = result.err().map_or_else(String::new, |e| e.to_string());
            if problem != last_problem {
                eprintln!("No recorder at {}: {problem}", socket.display());
                last_problem = problem;
            }
            thread::sleep(TRY_AGAIN);
        }
    };
    thread::Builder::new().name("recorder".into()).spawn(run).map(|_| ()).map_err(|e| e.to_string())
}

/// Goes on until the connection ends.
fn talk(hub: &Hub, socket: &Path, is_first: &mut bool) -> io::Result<()> {
    let mut stream = UnixStream::connect(socket)?;
    Request::Hello { version: VERSION }.write(&mut stream)?;
    let Notice::Welcome { version: VERSION, path, next, links } = Notice::read(&mut stream)? else {
        return Err(io::Error::other("it is of another version. Update both programs"));
    };
    let (requests, queue) = channel();
    let session = PathBuf::from(path);
    hub.listens_on(links);
    enter(hub, &session, next, &requests);
    // Once, when the server starts. A crash of the recorder is no reason to
    // send anything again.
    if std::mem::take(is_first) {
        hub.start_link();
    }
    // A test that never ended would look as if it were still running.
    let tests = Reader::open(&session).ok().and_then(|reader| reader.last_of(RecordKind::Test, 0).ok().flatten());
    let last_line = tests.and_then(|record| TestLine::read(&record.bytes));
    if last_line.is_some_and(|line| !matches!(line, TestLine::Ended { .. })) && !hub.tests.is_running() {
        let note = "The server or the recorder ended before the test did".into();
        hub.test_line(&TestLine::Ended { verdict: Verdict::Interrupted, note });
    }
    let out = stream.try_clone()?;
    thread::Builder::new().name("to-recorder".into()).spawn(move || {
        let _ = write_all(out, &queue);
    })?;
    loop {
        match Notice::read(&mut stream)? {
            Notice::Records(records) => hub.pass_on(&records),
            Notice::Status(status) => hub.status_changed(status),
            Notice::Sent { result: Err(problem), .. } => eprintln!("A command could not be sent: {problem}"),
            Notice::Sent { .. } => {}
            Notice::Welcome { path, next, .. } => enter(hub, Path::new(&path), next, &requests),
            Notice::Done { tag, result } => hub.done(tag, result),
        }
    }
}

/// Goes over to a session. Records from number `next` on will be told.
fn enter(hub: &Hub, session: &Path, next: u64, requests: &Sender<Request>) {
    println!("Recording to {}", session.display());
    let last = next.saturating_sub(1);
    hub.connected(session.into(), last, requests.clone(), last_command(session, last).as_deref());
    hub.keep("mission.kdl", hub.mission_text.clone().into_bytes());
    let bench = hub.bench().clone();
    hub.keep(BENCH, bench.into_bytes());
}

fn write_all(mut stream: UnixStream, queue: &Receiver<Request>) -> io::Result<()> {
    while let Ok(request) = queue.recv() {
        request.write(&mut stream)?;
    }
    Ok(())
}

/// The last command before a record, whose sequence count is the next to follow.
fn last_command(session: &Path, last: u64) -> Option<Vec<u8>> {
    let reader = Reader::open(session).ok()?;
    reader.last_of(RecordKind::Command, last.saturating_sub(LOOK_BACK)).ok().flatten().map(|record| record.bytes)
}
