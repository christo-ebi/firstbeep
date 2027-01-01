//! `firstbeep-recorder` owns the UDP link to the spacecraft. It stores everything
//! that arrives, passes it on to the server, and stores every command before it
//! sends it.
//!
//! It is a program of its own, and small on purpose: it has to go on when
//! everything else has failed. It does not look inside packets.
//!
//! - `receive`: takes datagrams from the system and does nothing else
//! - `store`: writes them to the session, then passes them on. The only thread
//!   that writes
//! - `recording`: which session that is, and changing to a new one
//! - `disk`: brings what was written safely onto the disk
//! - `serve`: talks to the server
//!
//! If one of them fails, the program ends with an error, so that the system
//! starts it again. Meanwhile the system keeps the port open and holds what
//! arrives.

mod counters;
mod disk;
mod options;
mod receive;
mod recording;
mod say;
mod serve;
mod store;

use std::net::UdpSocket;
use std::process::ExitCode;
use std::sync::Arc;
use std::sync::mpsc::{Sender, channel};
use std::thread;

use firstbeep_link::interface::Setup;
use firstbeep_link::{IncidentKind, paths};
use signal_hook::consts::{SIGINT, SIGTERM};
use signal_hook::iterator::Signals;

use counters::Counters;
use options::Options;
use recording::Recording;
use store::{Order, Store};

/// Datagrams that can wait for the disk: three seconds of 10,000 a second.
const QUEUE: usize = 32_768;

fn main() -> ExitCode {
    let words: Vec<String> = std::env::args().skip(1).collect();
    let options = match Options::read(&words) {
        Ok(options) => options,
        Err(problem) => {
            eprintln!("{problem}\n\n{}", options::USAGE);
            return ExitCode::from(2);
        }
    };
    match run(options) {
        Ok(()) => ExitCode::SUCCESS,
        Err(problem) => {
            eprintln!("firstbeep-recorder: {problem}");
            ExitCode::FAILURE
        }
    }
}

/// Runs until it is told to stop, or something fails.
fn run(options: Options) -> Result<(), String> {
    let (telemetry, tm_port) = telemetry_socket(options.tm_port)?;
    let door = serve::open(&options.socket.clone().unwrap_or_else(paths::recorder_socket))?;
    let folder = options.sessions.clone().unwrap_or_else(paths::sessions);
    let (changes, sessions) = channel();
    let recording = Recording::open(folder, options.starts_new, changes)?;
    println!("Recording to {}", recording.writer.path().display());

    let counters = Arc::new(Counters::default());
    let (arrivals, queue) = rtrb::RingBuffer::new(QUEUE);
    let (empty, spare) = rtrb::RingBuffer::new(QUEUE);
    let (orders, from_others) = channel();
    let (ended, end) = channel::<Result<(), String>>();
    let already_dropped = recording.writer.total(IncidentKind::DroppedBySystem).map_err(|e| e.to_string())?;

    {
        let (path, counters) = (recording.writer.path().to_owned(), counters.clone());
        spawn("disk", &ended, move || disk::run(&path, &sessions, &counters))?;
    }
    let store = {
        let commands = UdpSocket::bind((unspecified(&options), 0)).map_err(|e| format!("command socket: {e}"))?;
        let spacecraft = (options.ip, options.tc_port).into();
        let link = Setup::Udp { spacecraft: options.ip.to_string(), tm_port, tc_port: options.tc_port };
        let parts = store::Parts { recording, queue, empty, orders: from_others, commands, spacecraft, link };
        let counters = counters.clone();
        spawn("store", &ended, move || Store::new(parts, counters).run())?
    };
    {
        let (store, counters, ip) = (store.clone(), counters.clone(), options.ip);
        let out = receive::Out { arrivals, spare, store, counters, already_dropped };
        spawn("receive", &ended, move || receive::run(&telemetry, ip, out))?;
    }
    {
        let (orders, store) = (orders.clone(), store.clone());
        spawn("serve", &ended, move || serve::run(&door, &orders, &store))?;
    }
    let mut signals = Signals::new([SIGTERM, SIGINT]).map_err(|e| format!("signals: {e}"))?;
    spawn("signals", &ended, move || {
        if signals.forever().next().is_some() {
            // The store closes the session and ends, and with it the program.
            let _ = orders.send(Order::Stop);
            store.unpark();
            thread::park();
        }
        Ok(())
    })?;
    // The first thread to end decides.
    end.recv().unwrap_or_else(|_| Err("all threads ended".into()))
}

/// Starts a thread that reports how it ended.
fn spawn(
    name: &'static str,
    ended: &Sender<Result<(), String>>,
    work: impl FnOnce() -> Result<(), String> + Send + 'static,
) -> Result<thread::Thread, String> {
    let ended = ended.clone();
    let run = move || {
        let result = work().map_err(|problem| format!("{name}: {problem}"));
        let _ = ended.send(result);
    };
    let thread = thread::Builder::new().name(name.into()).spawn(run).map_err(|e| format!("{name}: {e}"))?;
    Ok(thread.thread().clone())
}

fn unspecified(options: &Options) -> std::net::IpAddr {
    match options.ip {
        std::net::IpAddr::V4(_) => std::net::Ipv4Addr::UNSPECIFIED.into(),
        std::net::IpAddr::V6(_) => std::net::Ipv6Addr::UNSPECIFIED.into(),
    }
}

/// The port that telemetry arrives at. The system may hold it for us.
fn telemetry_socket(port: u16) -> Result<(UdpSocket, u16), String> {
    let held = listenfd::ListenFd::from_env().take_udp_socket(0).map_err(|e| format!("the held port: {e}"))?;
    let socket = match held {
        Some(socket) => socket,
        None => UdpSocket::bind(("0.0.0.0", port)).map_err(|e| format!("UDP port {port}: {e}"))?,
    };
    let actual = socket.local_addr().map_err(|e| e.to_string())?.port();
    if port != 0 && actual != port {
        return Err(format!("the system holds UDP port {actual}, but telemetry arrives at {port}"));
    }
    receive::prepare(&socket).map_err(|e| format!("UDP port {actual}: {e}"))?;
    println!("Telemetry arrives at UDP port {actual}");
    Ok((socket, actual))
}
