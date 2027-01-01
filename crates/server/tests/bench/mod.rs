//! The server with a real recorder. Both programs, real sockets.
#![allow(dead_code, reason = "not every test file uses every helper")]

use std::collections::VecDeque;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpStream, UdpSocket};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::thread::sleep;
use std::time::{Duration, Instant};

use firstbeep_link::Record;
use firstbeep_link::web::{FromScreen, State, ToScreen, VERSION, Welcome, unpack};
use tungstenite::client::IntoClientRequest;
use tungstenite::{Message, WebSocket};

pub const MISSION: &str = r#"
mission "Test" standard="pus" {
    link "udp" ip="127.0.0.1" tm-port=1 tc-port=2 { on-start raw="18 80 C0 00 00 01 02 03"; }
}
subsystem "EPS" {
    app "PCU" apid=0x101 { param "BUS_V" type="f32"; report 1 { values "*"; }; command "PING" does="ping"; }
}
"#;

/// Everything that runs for one test, and is ended with it.
pub struct Bench {
    pub folder: PathBuf,
    pub recorder: Option<Child>,
    pub server: Option<Child>,
    /// Where commands arrive.
    pub spacecraft: UdpSocket,
    pub tm_port: u16,
    pub web_port: u16,
    /// More options for the server.
    pub extra: Vec<String>,
}

pub fn program(name: &str) -> PathBuf {
    let path = Path::new(env!("CARGO_BIN_EXE_firstbeep-server")).with_file_name(name);
    assert!(path.exists(), "run cargo build --workspace first: {} is missing", path.display());
    path
}

pub fn start(command: &mut Command) -> (Child, impl Iterator<Item = String> + use<>) {
    let mut child = command.stdout(Stdio::piped()).spawn().unwrap();
    let lines = BufReader::new(child.stdout.take().unwrap()).lines().map(Result::unwrap);
    (child, lines)
}

impl Bench {
    pub fn new(name: &str) -> Bench {
        let folder = std::env::temp_dir().join(format!("firstbeep-server-{}-{name}", std::process::id()));
        std::fs::create_dir_all(folder.join("web")).unwrap();
        std::fs::write(folder.join("web/index.html"), "<html><head></head>page</html>").unwrap();
        std::fs::write(folder.join("web/app-1.js"), "x".repeat(5000)).unwrap();
        std::fs::write(folder.join("mission.kdl"), MISSION).unwrap();
        let spacecraft = UdpSocket::bind("127.0.0.1:0").unwrap();
        spacecraft.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        let mut bench =
            Bench { folder, recorder: None, server: None, spacecraft, tm_port: 0, web_port: 0, extra: vec![] };
        bench.start_recorder();
        bench.start_server();
        bench
    }

    pub fn start_recorder(&mut self) {
        let tc_port = self.spacecraft.local_addr().unwrap().port();
        let (child, mut lines) = start(
            Command::new(program("firstbeep-recorder"))
                .args(["--ip", "127.0.0.1", "--tm-port", &self.tm_port.to_string(), "--tc-port", &tc_port.to_string()])
                .arg("--sessions")
                .arg(&self.folder)
                .arg("--socket")
                .arg(self.folder.join("socket")),
        );
        self.tm_port = lines.next().unwrap().rsplit(' ').next().unwrap().parse().unwrap();
        lines.next().unwrap();
        self.recorder = Some(child);
    }

    pub fn start_server(&mut self) {
        let listen = format!("127.0.0.1:{}", self.web_port);
        let (child, mut lines) = start(
            Command::new(program("firstbeep-server"))
                .args(&self.extra)
                .args(["--listen", &listen, "--mission"])
                .arg(self.folder.join("mission.kdl"))
                .arg("--web")
                .arg(self.folder.join("web"))
                .arg("--users")
                .arg(self.folder.join("users.kdl"))
                .arg("--sessions")
                .arg(&self.folder)
                .arg("--socket")
                .arg(self.folder.join("socket")),
        );
        let address = lines.find(|line| line.starts_with("Open ")).unwrap();
        self.web_port = address.rsplit(':').next().unwrap().parse().unwrap();
        self.server = Some(child);
        // Keeps the pipe open and empty.
        std::thread::spawn(move || lines.for_each(drop));
    }

    pub fn send_telemetry(&self, number: u32) {
        self.spacecraft.send_to(&number.to_be_bytes(), ("127.0.0.1", self.tm_port)).unwrap();
    }

    pub fn receive_command(&self) -> Vec<u8> {
        let mut buffer = [0; 100];
        let length = self.spacecraft.recv(&mut buffer).unwrap();
        buffer[..length].to_vec()
    }

    pub fn connect(&self, extra: &[(&'static str, &str)]) -> Result<Screen, tungstenite::Error> {
        let mut request = format!("ws://127.0.0.1:{}/link", self.web_port).into_client_request()?;
        for (name, value) in extra {
            request.headers_mut().insert(*name, value.parse().unwrap());
        }
        let stream = TcpStream::connect(("127.0.0.1", self.web_port))?;
        stream.set_read_timeout(Some(Duration::from_secs(5)))?;
        match tungstenite::client(request, stream) {
            Ok((socket, _)) => Ok(Screen(socket, VecDeque::new())),
            Err(tungstenite::HandshakeError::Failure(problem)) => Err(problem),
            Err(problem) => panic!("{problem}"),
        }
    }

    /// Joins, and waits until the server has found the recorder.
    pub fn join(&self, session: &str, after: u64) -> (Screen, Welcome) {
        let until = Instant::now() + Duration::from_secs(5);
        loop {
            let mut screen = self.connect(&[]).unwrap();
            screen.tell(&FromScreen::Join { version: VERSION, session: session.into(), after });
            match screen.next() {
                Some(ToScreen::Welcome(welcome)) => return (screen, welcome),
                other => assert!(Instant::now() < until, "{other:?}"),
            }
            sleep(Duration::from_millis(50));
        }
    }

    pub fn get(&self, path: &str, extra: &str) -> (String, Vec<u8>) {
        self.request("GET", path, extra, &[])
    }

    /// As a browser on this computer would ask.
    pub fn request(&self, method: &str, path: &str, extra: &str, body: &[u8]) -> (String, Vec<u8>) {
        let mut stream = TcpStream::connect(("127.0.0.1", self.web_port)).unwrap();
        let host = format!("127.0.0.1:{}", self.web_port);
        let length = body.len();
        write!(
            stream,
            "{method} {path} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\nContent-Length: {length}\r\n{extra}\r\n"
        )
        .unwrap();
        // The server may answer before it has read everything.
        let _ = stream.write_all(body);
        let mut bytes = vec![];
        stream.read_to_end(&mut bytes).unwrap();
        let split = bytes.windows(4).position(|w| w == b"\r\n\r\n").unwrap();
        (String::from_utf8(bytes[..split].to_vec()).unwrap(), bytes[split + 4..].to_vec())
    }
}

impl Drop for Bench {
    fn drop(&mut self) {
        for child in [&mut self.server, &mut self.recorder].into_iter().flatten() {
            let _ = child.kill();
            let _ = child.wait();
        }
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

pub fn end(child: &mut Option<Child>) {
    let mut child = child.take().unwrap();
    child.kill().unwrap();
    child.wait().unwrap();
}

/// A connection, and what came together with other messages.
pub struct Screen(WebSocket<TcpStream>, VecDeque<ToScreen>);

impl Screen {
    pub fn tell(&mut self, message: &FromScreen) {
        self.0.send(Message::Binary(message.to_bytes().into())).unwrap();
    }

    /// None once the connection has ended.
    pub fn next(&mut self) -> Option<ToScreen> {
        loop {
            if let Some(message) = self.1.pop_front() {
                return Some(message);
            }
            match self.0.read() {
                Ok(Message::Binary(bytes)) => self.1.extend(unpack(&bytes).unwrap()),
                Ok(Message::Close(_)) | Err(_) => return None,
                Ok(_) => {}
            }
        }
    }

    /// The next message, if there is one within a time.
    #[allow(dead_code, reason = "not every file of tests waits for silence")]
    pub fn next_within(&mut self, time: Duration) -> Option<ToScreen> {
        let limit = |socket: &WebSocket<TcpStream>, time| socket.get_ref().set_read_timeout(Some(time)).unwrap();
        limit(&self.0, time.max(Duration::from_millis(1)));
        let message = self.next();
        limit(&self.0, Duration::from_secs(5));
        message
    }

    /// Asks for older records. None if there are no more.
    #[allow(dead_code, reason = "not every file of tests looks back")]
    pub fn more(&mut self, after: u64, until: u64, count: u64) -> Option<Vec<Record>> {
        self.tell(&FromScreen::More { after, until, count });
        loop {
            if let ToScreen::Older(records) = self.next().expect("still connected") {
                return Some(records).filter(|records| !records.is_empty());
            }
        }
    }

    /// Records up to the first that `is_last` says yes to, with those that came
    /// together with it.
    pub fn records_until(&mut self, is_last: impl Fn(&Record) -> bool) -> Vec<Record> {
        self.collect(is_last, false)
    }

    /// The same, where answers come in between.
    pub fn records_after_answers(&mut self, is_last: impl Fn(&Record) -> bool) -> Vec<Record> {
        self.collect(is_last, true)
    }

    fn collect(&mut self, is_last: impl Fn(&Record) -> bool, skips_answers: bool) -> Vec<Record> {
        let mut all: Vec<Record> = vec![];
        while !all.iter().any(&is_last) {
            match self.next().expect("still connected") {
                ToScreen::Records(records) => all.extend(records),
                ToScreen::State(_) | ToScreen::Alerts(_) | ToScreen::Bench(_) | ToScreen::RunsheetsChanged => {}
                ToScreen::Control(_) | ToScreen::Interfaces(_) => {}
                ToScreen::Answer { .. } if skips_answers => {}
                other => panic!("{other:?}"),
            }
        }
        all
    }

    pub fn state_where(&mut self, fits: impl Fn(&State) -> bool) -> State {
        loop {
            if let Some(ToScreen::State(state)) = Some(self.next().expect("still connected"))
                && fits(&state)
            {
                return state;
            }
        }
    }
}

pub fn is(number: u32) -> impl Fn(&Record) -> bool {
    move |record| record.bytes == number.to_be_bytes()
}

pub fn are_consecutive(records: &[Record]) -> bool {
    records.windows(2).all(|pair| pair[1].id == pair[0].id + 1)
}
