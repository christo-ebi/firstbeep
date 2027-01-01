//! How fast the recorder is. Run it in a release build, on a quiet computer:
//! `cargo test --release -p firstbeep-recorder --test speed -- --ignored --nocapture`
#![allow(clippy::unwrap_used, clippy::indexing_slicing, reason = "a test may stop at the first surprise")]

use std::io::{BufRead, BufReader};
use std::net::UdpSocket;
use std::os::unix::net::UnixStream;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use firstbeep_link::Reader;
use firstbeep_link::protocol::{Notice, Request, VERSION};
use firstbeep_link::record::now;

/// Seconds at each speed. Set `SECONDS=600` for the long run.
fn seconds() -> u64 {
    std::env::var("SECONDS").ok().and_then(|s| s.parse().ok()).unwrap_or(8)
}

fn show(what: &str, mut times: Vec<i64>) {
    times.sort_unstable();
    let at = |share: f64| times[((times.len() - 1) as f64 * share) as usize] as f64 / 1e6;
    let count = times.len();
    println!("{what}: {count}, typical {:.3} ms, 99% {:.3} ms, worst {:.2} ms", at(0.5), at(0.99), at(1.0));
}

#[test]
#[ignore = "measures, and takes a while"]
fn datagram_to_server_and_command_to_link() {
    let folder = std::path::PathBuf::from(std::env::var("FOLDER").unwrap_or("/var/tmp/firstbeep-speed".into()));
    std::fs::create_dir_all(&folder).unwrap();
    let target = UdpSocket::bind("127.0.0.1:0").unwrap();
    let tc_port = target.local_addr().unwrap().port().to_string();
    let socket = folder.join("socket");
    let mut program = Command::new(env!("CARGO_BIN_EXE_firstbeep-recorder"))
        .args(["--ip", "127.0.0.1", "--tm-port", "0", "--tc-port", &tc_port, "--new"])
        .args(["--sessions", folder.to_str().unwrap(), "--socket", socket.to_str().unwrap()])
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut lines = BufReader::new(program.stdout.take().unwrap()).lines().map(Result::unwrap);
    let tm_port: u16 = lines.next().unwrap().rsplit(' ').next().unwrap().parse().unwrap();
    let session = lines.next().unwrap().strip_prefix("Recording to ").unwrap().to_string();
    let mut server = UnixStream::connect(&socket).unwrap();
    server.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    Request::Hello { version: VERSION }.write(&mut server).unwrap();
    // From here on, every record is told.
    assert!(matches!(Notice::read(&mut server).unwrap(), Notice::Welcome { .. }));

    let mut total = 0;
    let rates = std::env::var("RATE").ok().and_then(|r| r.parse().ok()).map_or(vec![1_000u64, 10_000], |r| vec![r]);
    for rate in rates {
        let count = rate * seconds();
        total += count;
        let sender = std::thread::spawn(move || {
            let from = UdpSocket::bind("127.0.0.1:0").unwrap();
            from.connect(("127.0.0.1", tm_port)).unwrap();
            let start = Instant::now();
            let mut bytes = [0u8; 150];
            for i in 0..count {
                let due = Duration::from_nanos(i * 1_000_000_000 / rate);
                std::thread::sleep(due.saturating_sub(start.elapsed()));
                bytes[..8].copy_from_slice(&now().to_le_bytes());
                from.send(&bytes).unwrap();
            }
        });
        let mut times = vec![];
        let until = Instant::now() + Duration::from_secs(seconds() + 10);
        while times.len() < count as usize && Instant::now() < until {
            if let Notice::Records(records) = Notice::read(&mut server).unwrap() {
                let here = now();
                times.extend(records.iter().map(|r| here - i64::from_le_bytes(r.bytes[..8].try_into().unwrap())));
            }
        }
        sender.join().unwrap();
        show(&format!("{rate} datagrams/s to the server"), times);
    }

    let mut times = vec![];
    let mut buffer = [0; 100];
    for tag in 0..200 {
        let start = now();
        Request::Send { tag, bytes: vec![1; 20] }.write(&mut server).unwrap();
        target.recv(&mut buffer).unwrap();
        times.push(now() - start);
        std::thread::sleep(Duration::from_millis(5));
    }
    show("commands, stored on the disk, to the link", times);
    let overview = Reader::open(session.as_ref()).unwrap().overview().unwrap();
    println!("stored {} of {}", overview.records, total + 200);
    let size = |end: &str| std::fs::metadata(format!("{session}{end}")).map_or(0.0, |f| f.len() as f64 / 1e6);
    println!("the session has {:.0} MB, its journal {:.0} MB", size(""), size("-wal"));
    assert!(size("-wal") < 200.0, "the journal must not grow without end");
    program.kill().unwrap();
    program.wait().unwrap();
    // While it starts again, packets can only wait in the port.
    let start = Instant::now();
    let mut again = Command::new(env!("CARGO_BIN_EXE_firstbeep-recorder"))
        .args(["--ip", "127.0.0.1", "--tm-port", "0", "--tc-port", &tc_port])
        .args(["--sessions", folder.to_str().unwrap(), "--socket", socket.to_str().unwrap()])
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut lines = BufReader::new(again.stdout.take().unwrap()).lines().map(Result::unwrap);
    assert!(lines.nth(1).unwrap().ends_with(&session), "the same session goes on");
    println!("ready again after {:.0} ms", start.elapsed().as_secs_f64() * 1e3);
    again.kill().unwrap();
    again.wait().unwrap();
    std::fs::remove_dir_all(&folder).unwrap();
    assert_eq!(overview.records, total + 200);
}
