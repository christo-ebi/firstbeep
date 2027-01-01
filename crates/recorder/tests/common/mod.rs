//! Starts a real recorder, with real sockets.
#![allow(dead_code, reason = "not every test file uses every helper")]

use std::io::{BufRead, BufReader};
use std::net::UdpSocket;
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::thread::sleep;
use std::time::{Duration, Instant};

use firstbeep_link::protocol::{Notice, Request, VERSION};
use firstbeep_link::{Reader, Record};

pub const SPACECRAFT: &str = "127.0.0.2";

/// A folder that is removed at the end.
pub struct Folder(pub PathBuf);

impl Folder {
    pub fn new(name: &str) -> Folder {
        let path = std::env::temp_dir().join(format!("firstbeep-test-{}-{name}", std::process::id()));
        std::fs::create_dir_all(&path).unwrap();
        Folder(path)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

pub struct Recorder {
    pub program: Child,
    pub session: PathBuf,
    pub tm_port: u16,
    pub socket: PathBuf,
}

impl Recorder {
    pub fn start(folder: &Folder, tm_port: u16, tc_port: u16) -> Recorder {
        let socket = folder.0.join("socket");
        let mut program = Command::new(env!("CARGO_BIN_EXE_firstbeep-recorder"))
            .args(["--ip", SPACECRAFT, "--tm-port", &tm_port.to_string(), "--tc-port", &tc_port.to_string()])
            .args(["--sessions", folder.0.to_str().unwrap(), "--socket", socket.to_str().unwrap()])
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut lines = BufReader::new(program.stdout.take().unwrap()).lines().map(Result::unwrap);
        let tm_port = lines.next().unwrap().rsplit(' ').next().unwrap().parse().unwrap();
        let session = lines.next().unwrap().strip_prefix("Recording to ").unwrap().into();
        Recorder { program, session, tm_port, socket }
    }

    pub fn connect(&self) -> UnixStream {
        let until = Instant::now() + Duration::from_secs(5);
        let mut stream = loop {
            match UnixStream::connect(&self.socket) {
                Ok(stream) => break stream,
                Err(_) if Instant::now() < until => sleep(Duration::from_millis(5)),
                Err(problem) => panic!("{problem}"),
            }
        };
        stream.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        Request::Hello { version: VERSION }.write(&mut stream).unwrap();
        stream
    }

    pub fn reader(&self) -> Reader {
        Reader::open(&self.session).unwrap()
    }

    pub fn kill(&mut self) {
        self.program.kill().unwrap();
        self.program.wait().unwrap();
    }

    pub fn stop(&mut self) {
        let id = self.program.id().to_string();
        assert!(Command::new("kill").args(["-TERM", &id]).status().unwrap().success());
        assert!(self.program.wait().unwrap().success());
    }
}

impl Drop for Recorder {
    fn drop(&mut self) {
        let _ = self.program.kill();
        let _ = self.program.wait();
    }
}

pub fn spacecraft(recorder: &Recorder) -> UdpSocket {
    let socket = UdpSocket::bind((SPACECRAFT, 0)).unwrap();
    socket.connect(("127.0.0.1", recorder.tm_port)).unwrap();
    socket
}

/// The next records, with everything else left out.
pub fn next_records(stream: &mut UnixStream) -> Vec<Record> {
    loop {
        if let Notice::Records(records) = Notice::read(stream).unwrap() {
            return records;
        }
    }
}

pub fn collect(stream: &mut UnixStream, count: usize) -> Vec<Record> {
    let mut all = vec![];
    while all.len() < count {
        all.extend(next_records(stream));
    }
    all
}
