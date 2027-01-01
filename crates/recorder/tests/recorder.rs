//! The recorder as a whole: a real program with real sockets.
#![allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::panic,
    reason = "a test may stop at the first surprise"
)]

mod common;

use std::net::UdpSocket;
use std::process::Command;
use std::thread::sleep;
use std::time::{Duration, Instant};

use common::{Folder, Recorder, SPACECRAFT, collect, next_records, spacecraft};
use firstbeep_link::protocol::{Notice, Request};
use firstbeep_link::{IncidentKind, Reader, Record, RecordKind};

#[test]
fn telemetry_is_stored_and_passed_on_unchanged() {
    let folder = Folder::new("telemetry");
    let recorder = Recorder::start(&folder, 0, 9);
    let mut server = recorder.connect();
    assert!(matches!(Notice::read(&mut server).unwrap(), Notice::Welcome { next: 1, .. }));
    // From another address: not for us.
    let stranger = UdpSocket::bind("127.0.0.3:0").unwrap();
    stranger.send_to(b"who?", ("127.0.0.1", recorder.tm_port)).unwrap();
    let from = spacecraft(&recorder);
    let sent: Vec<Vec<u8>> = vec![vec![], vec![0xFF], (0..=255).collect(), vec![7; 60_000]];
    sent.iter().for_each(|bytes| {
        from.send(bytes).unwrap();
    });
    let told = collect(&mut server, sent.len());
    assert_eq!(told.iter().map(|r| &r.bytes).collect::<Vec<_>>(), sent.iter().collect::<Vec<_>>());
    assert_eq!(told.iter().map(|r| r.id).collect::<Vec<_>>(), [1, 2, 3, 4]);
    let age = firstbeep_link::record::now() - told[0].t;
    assert!((0..2_000_000_000).contains(&age), "{age}");
    // Whatever was told is in the session already.
    assert_eq!(recorder.reader().records(0, 100).unwrap(), told);
    let status = loop {
        if let Notice::Status(status) = Notice::read(&mut server).unwrap() {
            break status;
        }
    };
    assert_eq!((status.is_recording, status.received, status.strangers, status.lost), (true, 4, 1, 0));
}

#[test]
fn a_command_is_stored_before_it_is_sent() {
    let folder = Folder::new("command");
    let target = UdpSocket::bind((SPACECRAFT, 0)).unwrap();
    target.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    let recorder = Recorder::start(&folder, 0, target.local_addr().unwrap().port());
    let mut server = recorder.connect();
    let bytes = vec![0x19, 0x01, 0xC0, 0x33];
    Request::Send { tag: 42, bytes: bytes.clone() }.write(&mut server).unwrap();
    let mut buffer = [0; 100];
    let length = target.recv(&mut buffer).unwrap();
    // It has arrived, so it must be there.
    let stored = recorder.reader().records(0, 10).unwrap();
    assert_eq!((buffer[..length].to_vec(), stored.len(), stored[0].kind), (bytes, 1, RecordKind::Command));
    let answer = loop {
        if let Notice::Sent { tag, result } = Notice::read(&mut server).unwrap() {
            break (tag, result);
        }
    };
    assert_eq!(answer, (42, Ok(1)));
    // Longer than any datagram.
    Request::Send { tag: 43, bytes: vec![0; 70_000] }.write(&mut server).unwrap();
    let answer = loop {
        if let Notice::Sent { tag, result } = Notice::read(&mut server).unwrap() {
            break (tag, result.is_err());
        }
    };
    assert_eq!(answer, (43, true));
    assert!(recorder.reader().incidents().unwrap().iter().any(|i| i.kind == IncidentKind::NotSent && i.count == 2));
}

#[test]
fn a_session_is_continued_after_a_crash_but_not_after_a_stop() {
    let folder = Folder::new("sessions");
    let mut first = Recorder::start(&folder, 0, 9);
    spacecraft(&first).send(b"one").unwrap();
    collect_one(&first);
    // Another recorder must not take over the link.
    let output = Command::new(env!("CARGO_BIN_EXE_firstbeep-recorder"))
        .args(["--ip", SPACECRAFT, "--tm-port", "0", "--tc-port", "9", "--sessions", folder.0.to_str().unwrap()])
        .args(["--socket", first.socket.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(String::from_utf8_lossy(&output.stderr).contains("another recorder is running"));
    first.kill();

    let mut second = Recorder::start(&folder, 0, 9);
    assert_eq!(second.session, first.session);
    second.stop();
    // The file alone is complete.
    let copy = folder.0.join("copy");
    std::fs::copy(&second.session, &copy).unwrap();
    assert_eq!(Reader::open(&copy).unwrap().overview().unwrap().records, 1);
    let kinds: Vec<_> = second.reader().incidents().unwrap().iter().map(|i| i.kind).collect();
    assert_eq!(kinds, [IncidentKind::Started, IncidentKind::Started, IncidentKind::Stopped]);
    sleep(Duration::from_millis(1100)); // names have whole seconds
    assert_ne!(Recorder::start(&folder, 0, 9).session, first.session);
}

fn collect_one(recorder: &Recorder) {
    let until = Instant::now() + Duration::from_secs(5);
    while recorder.reader().overview().unwrap().records == 0 {
        assert!(Instant::now() < until);
        sleep(Duration::from_millis(5));
    }
}

#[test]
fn a_server_that_hangs_holds_nobody_up() {
    let folder = Folder::new("hanging");
    let recorder = Recorder::start(&folder, 0, 9);
    let _hangs = recorder.connect();
    let from = spacecraft(&recorder);
    let count = 40_000u64;
    for i in 0..count {
        from.send(&[1; 1000]).unwrap();
        if i % 100 == 0 {
            sleep(Duration::from_millis(5));
        }
    }
    let until = Instant::now() + Duration::from_secs(10);
    while recorder.reader().overview().unwrap().records < count && Instant::now() < until {
        sleep(Duration::from_millis(20));
    }
    assert_eq!(recorder.reader().overview().unwrap().records, count);
    // A new server is served at once.
    let mut server = recorder.connect();
    assert!(matches!(Notice::read(&mut server).unwrap(), Notice::Welcome { next, .. } if next == count + 1));
}

#[test]
fn when_nothing_can_be_stored_telemetry_goes_on_and_everyone_is_told() {
    let folder = Folder::new("broken");
    let recorder = Recorder::start(&folder, 0, 9);
    let mut server = recorder.connect();
    // From here on, every record is told.
    assert!(matches!(Notice::read(&mut server).unwrap(), Notice::Welcome { .. }));
    let from = spacecraft(&recorder);
    from.send(b"good").unwrap();
    assert_eq!(next_records(&mut server)[0].id, 1);
    let other = rusqlite::Connection::open(&recorder.session).unwrap();
    other.execute_batch("ALTER TABLE record RENAME TO hidden").unwrap();
    from.send(b"lost").unwrap();
    let mut was_told = false;
    let shown = loop {
        match Notice::read(&mut server).unwrap() {
            Notice::Status(status) => was_told |= !status.is_recording,
            Notice::Records(records) => break records,
            _ => {}
        }
    };
    assert_eq!((shown[0].id, shown[0].bytes.as_slice(), was_told), (2, b"lost".as_slice(), true));
    other.execute_batch("ALTER TABLE hidden RENAME TO record").unwrap();
    from.send(b"good again").unwrap();
    assert_eq!(next_records(&mut server)[0].id, 3);
    let reader = recorder.reader();
    assert_eq!(reader.missing_ids().unwrap(), [(2, 2)]);
    assert!(reader.incidents().unwrap().iter().any(|i| i.kind == IncidentKind::NotStored && i.count == 1));
}

/// Telemetry goes on arriving while the recorder is killed again and again.
#[test]
fn being_killed_loses_nothing_that_was_shown() {
    let folder = Folder::new("killed");
    let mut recorder = Recorder::start(&folder, 0, 9);
    let port = recorder.tm_port;
    let from = spacecraft(&recorder);
    let sender = std::thread::spawn(move || {
        for i in 0u32.. {
            // Refused while nobody listens. The last one tells how many there were.
            if from.send(&i.to_be_bytes()).is_err() && i > 2_000_000 {
                break;
            }
            sleep(Duration::from_micros(200));
            if i % 64 == 0 && std::env::temp_dir().join(format!("firstbeep-end-{}", std::process::id())).exists() {
                break;
            }
        }
    });
    let mut shown = vec![];
    for round in 0..100u64 {
        let mut server = recorder.connect();
        let until = Instant::now() + Duration::from_millis(10 + round * 37 % 50);
        while Instant::now() < until {
            if let Ok(Notice::Records(records)) = Notice::read(&mut server) {
                shown.extend(records);
            }
        }
        recorder.kill();
        recorder = Recorder::start(&folder, port, 9);
    }
    let end = std::env::temp_dir().join(format!("firstbeep-end-{}", std::process::id()));
    std::fs::write(&end, "").unwrap();
    sender.join().unwrap();
    std::fs::remove_file(&end).unwrap();

    let reader = recorder.reader();
    assert_eq!(reader.damage().unwrap(), Vec::<String>::new());
    assert_eq!(reader.missing_ids().unwrap(), []);
    let mut stored = vec![];
    loop {
        let more = reader.records(stored.last().map_or(0, |r: &Record| r.id), 10_000).unwrap();
        if more.is_empty() {
            break;
        }
        stored.extend(more);
    }
    assert!(shown.len() > 1_000, "{}", shown.len());
    // Records that were shown are there, with the same number and contents.
    assert!(shown.iter().all(|record| stored.get(record.id as usize - 1) == Some(record)));
    // What arrived while no recorder ran can be told from the starts.
    let starts = reader.incidents().unwrap().iter().filter(|i| i.kind == IncidentKind::Started).count();
    assert_eq!(starts, 101);
    let number = |record: &Record| u32::from_be_bytes(record.bytes.as_slice().try_into().unwrap());
    assert!(stored.windows(2).all(|pair| number(&pair[0]) < number(&pair[1])), "in order, and nothing twice");
}
