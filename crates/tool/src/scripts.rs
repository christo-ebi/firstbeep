//! `firstbeep test`: runs test scripts from the command line, for example every
//! night. The server runs them; this only asks for them and tells what happens.

use std::collections::VecDeque;
use std::io::{self, BufRead, Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, channel};
use std::thread;
use std::time::Duration;

use firstbeep_core::run::{TestLine, Verdict};
use firstbeep_link::record::seconds;
use firstbeep_link::web::{FromScreen, ToScreen, VERSION, unpack};
use firstbeep_link::{RecordKind, paths};
use signal_hook::consts::SIGINT;
use tungstenite::client::IntoClientRequest;
use tungstenite::http::HeaderValue;
use tungstenite::{Message, WebSocket};

/// How often it looks whether Ctrl+C was pressed.
const LOOK_EVERY: Duration = Duration::from_millis(200);

struct Wish {
    server: SocketAddr,
    /// `heater`, `heater.star` or `heater.star:test_on`. None for all.
    only: Vec<String>,
    allows_critical: bool,
    junit: Option<PathBuf>,
}

/// A test in the list of the server.
struct Test {
    file: String,
    name: String,
    about: String,
    is_critical: bool,
}

struct Outcome {
    test: Test,
    verdict: Verdict,
    note: String,
    seconds: f64,
}

pub fn run(words: &[&str]) -> Result<(), String> {
    let wish = read(words)?;
    let tests = choose(&fetch_list(wish.server)?, &wish)?;
    let mut server = Server::join(wish.server)?;
    let mut outcomes = vec![];
    for test in tests {
        let outcome = server.run(test)?;
        let was_stopped = outcome.verdict == Verdict::Stopped;
        outcomes.push(outcome);
        if was_stopped {
            break;
        }
    }
    if let Some(path) = &wish.junit {
        std::fs::write(path, junit(&outcomes)).map_err(|e| format!("{}: {e}", path.display()))?;
    }
    let passed = outcomes.iter().filter(|o| o.verdict == Verdict::Passed).count();
    let summary = format!("{passed} of {} passed", outcomes.len());
    if passed == outcomes.len() {
        println!("{summary}");
        Ok(())
    } else {
        Err(summary)
    }
}

fn read(words: &[&str]) -> Result<Wish, String> {
    let server = SocketAddr::from(([127, 0, 0, 1], 8090));
    let mut wish = Wish { server, only: vec![], allows_critical: false, junit: None };
    let mut words = words.iter();
    while let Some(word) = words.next() {
        match *word {
            "--critical" => wish.allows_critical = true,
            "--server" => {
                let address = words.next().ok_or("--server needs an address such as 127.0.0.1:8090")?;
                wish.server = address.parse().map_err(|_| format!("\"{address}\" is not an address"))?;
            }
            "--junit" => wish.junit = Some(words.next().ok_or("--junit needs a file")?.into()),
            option if option.starts_with('-') => return Err(format!("There is no option {option}")),
            name => wish.only.push(name.into()),
        }
    }
    Ok(wish)
}

/// Shows a server on this computer that the same person runs both programs. Never
/// sent to another computer, which could use it.
fn proof(server: SocketAddr) -> Option<String> {
    let file = paths::server_token(&paths::recorder_socket(), server.port());
    let token = std::fs::read_to_string(file).ok().filter(|_| server.ip().is_loopback())?;
    Some(format!("Bearer {}", token.trim()))
}

fn fetch_list(server: SocketAddr) -> Result<String, String> {
    let explain = |e: io::Error| format!("No server at {server}: {e}. Start it with `firstbeep up`");
    let mut stream = TcpStream::connect(server).map_err(explain)?;
    let proof = proof(server).map(|proof| format!("Authorization: {proof}\r\n")).unwrap_or_default();
    write!(stream, "GET /tests.txt HTTP/1.1\r\nHost: {server}\r\nConnection: close\r\n{proof}\r\n").map_err(explain)?;
    let mut answer = String::new();
    stream.read_to_string(&mut answer).map_err(explain)?;
    let (head, body) = answer.split_once("\r\n\r\n").unwrap_or((&answer, ""));
    if head.starts_with("HTTP/1.1 200") {
        Ok(body.into())
    } else {
        Err(format!("The server cannot list tests: {body}"))
    }
}

/// The tests that are wanted, from the server's list.
fn choose(list: &str, wish: &Wish) -> Result<Vec<Test>, String> {
    let is_wanted = |file: &str, name: &str| {
        let short = file.trim_end_matches(".star");
        let fits = |only: &String| {
            let (script, test) = only.split_once(':').map_or((only.as_str(), None), |(s, t)| (s, Some(t)));
            (script == file || script == short) && test.is_none_or(|test| test == name)
        };
        wish.only.is_empty() || wish.only.iter().any(fits)
    };
    let mut tests: Vec<Test> = vec![];
    let (mut file, mut is_critical) = ("", false);
    for line in list.lines() {
        match line.split('\t').collect::<Vec<_>>()[..] {
            ["script", name, kind, problem] => {
                if !problem.is_empty() && wish.only.iter().all(|only| name.starts_with(only.as_str())) {
                    return Err(format!("{name} cannot be used. {problem}"));
                }
                (file, is_critical) = (name, kind == "critical");
            }
            ["test", name, about] if is_wanted(file, name) => {
                tests.push(Test { file: file.into(), name: name.into(), about: about.into(), is_critical });
            }
            _ => {}
        }
    }
    if tests.is_empty() {
        return Err("There is no such test".into());
    }
    match tests.iter().find(|test| test.is_critical && !wish.allows_critical) {
        Some(test) => Err(format!("{} sends critical commands. Add --critical if it may", test.file)),
        None => Ok(tests),
    }
}

struct Server {
    socket: WebSocket<TcpStream>,
    /// Came together with others, and was not looked at yet.
    arrived: VecDeque<ToScreen>,
    /// Records up to this one are from before.
    last: u64,
    wants_stop: Arc<AtomicBool>,
}

impl Server {
    fn join(address: SocketAddr) -> Result<Server, String> {
        let stream = TcpStream::connect(address).map_err(|e| e.to_string())?;
        let mut request = format!("ws://{address}/link").into_client_request().map_err(|e| e.to_string())?;
        if let Some(proof) = proof(address).and_then(|proof| HeaderValue::from_str(&proof).ok()) {
            request.headers_mut().insert("authorization", proof);
        }
        let connected = tungstenite::client(request, stream);
        let (mut socket, _) = connected.map_err(|e| e.to_string())?;
        let join = FromScreen::Join { version: VERSION, session: String::new(), after: 0 };
        socket.send(Message::Binary(join.to_bytes().into())).map_err(|e| e.to_string())?;
        let mut server = Server { socket, arrived: VecDeque::new(), last: 0, wants_stop: Arc::default() };
        server.last = match server.next()? {
            Some(ToScreen::Welcome(welcome)) if !welcome.can_command => {
                if let Some(holder) = welcome.control.find(welcome.control.holder) {
                    return Err(format!("{} has control, so no tests can be run from here", holder.name));
                }
                return Err("This device may only look, so it cannot run tests".into());
            }
            Some(ToScreen::Welcome(welcome)) => welcome.last,
            Some(ToScreen::Problem(problem)) => return Err(problem),
            _ => return Err("The server gives no sensible answer".into()),
        };
        server.socket.get_ref().set_read_timeout(Some(LOOK_EVERY)).map_err(|e| e.to_string())?;
        signal_hook::flag::register(SIGINT, server.wants_stop.clone()).map_err(|e| e.to_string())?;
        Ok(server)
    }

    fn tell(&mut self, message: &FromScreen) -> Result<(), String> {
        self.socket.send(Message::Binary(message.to_bytes().into())).map_err(|e| e.to_string())
    }

    /// The next message, or None if there is none for a moment.
    fn next(&mut self) -> Result<Option<ToScreen>, String> {
        if let Some(message) = self.arrived.pop_front() {
            return Ok(Some(message));
        }
        match self.socket.read() {
            Ok(Message::Binary(bytes)) => {
                self.arrived.extend(unpack(&bytes).map_err(|e| e.to_string())?);
                Ok(self.arrived.pop_front())
            }
            Ok(_) => Ok(None),
            Err(tungstenite::Error::Io(e))
                if matches!(e.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut) =>
            {
                Ok(None)
            }
            Err(problem) => Err(format!("The connection to the server ended: {problem}")),
        }
    }

    /// Runs a test and tells what it does, until it ends.
    fn run(&mut self, test: Test) -> Result<Outcome, String> {
        println!("{} ({}: {})", if test.about.is_empty() { &test.name } else { &test.about }, test.file, test.name);
        self.tell(&FromScreen::RunTest { tag: 0, at: 0, file: test.file.clone(), test: test.name.clone() })?;
        let mut started = None;
        let mut asked: Option<Receiver<bool>> = None;
        loop {
            // The test can end while nobody has answered yet.
            if let Some(yes) = asked.as_ref().and_then(|answer| answer.try_recv().ok()) {
                asked = None;
                self.tell(&FromScreen::AnswerTest { yes })?;
            }
            if self.wants_stop.swap(false, Ordering::Relaxed) {
                eprintln!("Stopping. Press Ctrl+C again to stop tidying up as well");
                self.tell(&FromScreen::StopTest)?;
            }
            let records = match self.next()? {
                Some(ToScreen::Records(records)) => records,
                Some(ToScreen::Answer { result: Err(problem), .. }) => return Err(problem),
                _ => continue,
            };
            let last = self.last;
            for record in records.into_iter().filter(|r| r.id > last && r.kind == RecordKind::Test) {
                let t = seconds(record.t);
                match TestLine::read(&record.bytes) {
                    Some(TestLine::Started { file, name, .. }) if (&file, &name) == (&test.file, &test.name) => {
                        started = Some(t);
                    }
                    Some(TestLine::Step { mark, line, text, note }) => {
                        let sign = mark.map_or("·", |ok| if ok { "✓" } else { "✗" });
                        println!("  {sign} {line:>3}  {text}  {note}");
                    }
                    Some(TestLine::Asked(question)) => {
                        asked = Some(ask(&question)?);
                    }
                    Some(TestLine::Ended { verdict, note }) => {
                        let Some(started) = started else { continue };
                        println!("  {} in {:.1} s  {note}\n", verdict.label(), t - started);
                        self.last = record.id;
                        return Ok(Outcome { test, verdict, note, seconds: t - started });
                    }
                    _ => {}
                }
            }
        }
    }
}

/// Asks in the terminal. The answer comes when it comes.
fn ask(question: &str) -> Result<Receiver<bool>, String> {
    print!("  ? {question} (y/n) ");
    io::stdout().flush().map_err(|e| e.to_string())?;
    let (tell, answer) = channel();
    thread::spawn(move || {
        let mut line = String::new();
        // Without any input, nobody can say yes.
        let _ = io::stdin().lock().read_line(&mut line);
        let _ = tell.send(line.trim().to_lowercase().starts_with('y'));
    });
    Ok(answer)
}

/// The results in the form that build servers read.
fn junit(outcomes: &[Outcome]) -> String {
    let plain =
        |text: &str| text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;");
    let count = |verdict: Verdict| outcomes.iter().filter(|o| o.verdict == verdict).count();
    let failed = count(Verdict::Failed);
    let errors = outcomes.len() - failed - count(Verdict::Passed);
    let mut text = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<testsuite name=\"firstbeep\" tests=\"{}\" failures=\"{failed}\" errors=\"{errors}\">\n",
        outcomes.len()
    );
    for Outcome { test, verdict, note, seconds } in outcomes {
        let (class, name, note) = (plain(&test.file), plain(&test.name), plain(note));
        let inside = match verdict {
            Verdict::Passed => String::new(),
            Verdict::Failed => format!("<failure message=\"{note}\"/>"),
            other => format!("<error message=\"{}: {note}\"/>", other.label()),
        };
        text +=
            &format!("  <testcase classname=\"{class}\" name=\"{name}\" time=\"{seconds:.3}\">{inside}</testcase>\n");
    }
    text + "</testsuite>\n"
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIST: &str = "script\theater.star\t\t\ntest\ttest_on\tHeater on\ntest\ttest_off\t\n\
                        script\tmodes.star\tcritical\t\ntest\ttest_safe\t\nscript\tbad.star\t\tline 3\n";

    fn chosen(words: &[&str]) -> Result<Vec<String>, String> {
        Ok(choose(LIST, &read(words).unwrap())?.into_iter().map(|t| t.name).collect())
    }

    #[test]
    fn tests_are_chosen_by_script_and_name() {
        assert_eq!(chosen(&["heater"]).unwrap(), ["test_on", "test_off"]);
        assert_eq!(chosen(&["heater.star:test_off"]).unwrap(), ["test_off"]);
        assert_eq!(chosen(&["modes", "--critical"]).unwrap(), ["test_safe"]);
        assert!(chosen(&["modes"]).unwrap_err().contains("--critical"));
        assert!(chosen(&["nothing"]).unwrap_err().contains("no such test"));
        // With all of them wanted, a script that cannot be read is not passed over.
        assert!(chosen(&[]).unwrap_err().contains("bad.star"));
        assert!(read(&["--fast"]).is_err() && read(&["--server", "here"]).is_err());
    }

    #[test]
    fn results_are_written_for_build_servers() {
        let test =
            |name: &str| Test { file: "a.star".into(), name: name.into(), about: String::new(), is_critical: false };
        let outcome =
            |name, verdict, note: &str| Outcome { test: test(name), verdict, note: note.into(), seconds: 1.5 };
        let text = junit(&[
            outcome("test_a", Verdict::Passed, ""),
            outcome("test_b", Verdict::Failed, "BUS_V < 27 & \"low\""),
            outcome("test_c", Verdict::Broken, "x"),
        ]);
        assert!(text.contains("tests=\"3\" failures=\"1\" errors=\"1\""));
        assert!(text.contains("<failure message=\"BUS_V &lt; 27 &amp; &quot;low&quot;\"/>"), "{text}");
        assert!(text.contains("<error message=\"Script mistake: x\"/>"));
    }
}
