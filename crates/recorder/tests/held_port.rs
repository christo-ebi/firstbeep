//! What the system keeps while the recorder is killed. Needs systemd:
//! `cargo test -p firstbeep-recorder --test held_port -- --ignored --nocapture`
#![allow(clippy::unwrap_used, reason = "a test may stop at the first surprise")]

use std::net::UdpSocket;
use std::process::Command;
use std::thread::sleep;
use std::time::{Duration, Instant};

use firstbeep_link::{IncidentKind, Reader};

const KILLS: u32 = 20;

fn systemctl(words: &[&str]) -> String {
    let output = Command::new("systemctl").arg("--user").args(words).output().unwrap();
    String::from_utf8(output.stdout).unwrap().trim().to_string()
}

#[test]
#[ignore = "starts a service of the user"]
fn nothing_is_lost_while_the_recorder_restarts() {
    let folder = std::env::temp_dir().join(format!("firstbeep-held-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let port = UdpSocket::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let name = format!("firstbeep-held-{}", std::process::id());
    let program = env!("CARGO_BIN_EXE_firstbeep-recorder");
    let status = Command::new("systemd-run")
        .args(["--user", "--quiet", &format!("--unit={name}")])
        .arg(format!("--socket-property=ListenDatagram=127.0.0.1:{port}"))
        .args(["--socket-property=ReceiveBuffer=4M", "--socket-property=Timestamping=ns"])
        .args(["--property=Restart=always", "--property=RestartSec=20ms", "--property=StartLimitIntervalSec=0"])
        .args([program, "--ip", "127.0.0.1", "--tm-port", &port.to_string(), "--tc-port", "9"])
        .args(["--sessions", folder.to_str().unwrap(), "--socket", folder.join("socket").to_str().unwrap()])
        .status()
        .unwrap();
    assert!(status.success());

    let sender = std::thread::spawn(move || {
        let from = UdpSocket::bind("127.0.0.1:0").unwrap();
        from.connect(("127.0.0.1", port)).unwrap();
        let start = Instant::now();
        // A thousand a second, for as long as the recorder is being killed.
        let count = KILLS * 400;
        for i in 0..count {
            sleep(Duration::from_millis(i.into()).saturating_sub(start.elapsed()));
            from.send(&i.to_be_bytes()).unwrap();
        }
        count
    });
    for _ in 0..KILLS {
        sleep(Duration::from_millis(390));
        systemctl(&["kill", "--signal=KILL", &format!("{name}.service")]);
    }
    let sent = sender.join().unwrap();
    sleep(Duration::from_secs(1));
    systemctl(&["stop", &format!("{name}.socket"), &format!("{name}.service")]);
    systemctl(&["reset-failed", &format!("{name}.service")]);

    let session = std::fs::read_dir(&folder).unwrap().map(|f| f.unwrap().path());
    let sessions: Vec<_> = session.filter(|path| path.extension().is_some_and(|e| e == "db")).collect();
    assert_eq!(sessions.len(), 1, "every start continued the same session");
    let reader = Reader::open(sessions.first().unwrap()).unwrap();
    let stored: Vec<u32> = reader
        .records(0, usize::MAX >> 1)
        .unwrap()
        .iter()
        .map(|r| u32::from_be_bytes(r.bytes.as_slice().try_into().unwrap()))
        .collect();
    let starts = reader.incidents().unwrap().iter().filter(|i| i.kind == IncidentKind::Started).count();
    println!("killed {KILLS} times, started {starts} times, stored {} of {sent}", stored.len());
    let missing: Vec<u32> = (0..sent).filter(|i| stored.binary_search(i).is_err()).collect();
    println!("missing: {missing:?}");
    std::fs::remove_dir_all(&folder).unwrap();
    assert!(starts as u32 > KILLS / 2);
    assert!(stored.is_sorted_by(|a, b| a < b), "in order, and nothing twice");
    // At each kill, what was taken from the system but not yet written is lost.
    assert!(missing.len() as u32 <= KILLS, "{} missing", missing.len());
}
