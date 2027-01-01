//! Starting a new session, stopping, and changing the folder, while telemetry
//! keeps coming.
#![allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::panic,
    reason = "a test may stop at the first surprise"
)]

mod common;

use std::net::UdpSocket;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::thread::sleep;
use std::time::Duration;

use common::{Folder, Recorder, SPACECRAFT, next_records, spacecraft};
use firstbeep_link::protocol::{Notice, Request};
use firstbeep_link::{IncidentKind, Reader, Record};

/// Asks for something, and returns the session that was changed to, the records
/// that came meanwhile, and the answer.
fn ask(server: &mut UnixStream, request: &Request) -> (Option<PathBuf>, Vec<Record>, Result<(), String>) {
    request.write(server).unwrap();
    let (mut session, mut records) = (None, vec![]);
    loop {
        match Notice::read(server).unwrap() {
            Notice::Welcome { path, next, .. } => {
                assert_eq!(next, 1);
                session = Some(path.into());
            }
            Notice::Records(more) => records.extend(more),
            Notice::Done { tag: 7, result } => return (session, records, result),
            _ => {}
        }
    }
}

/// From here on, every record is told.
fn join(recorder: &Recorder) -> UnixStream {
    let mut server = recorder.connect();
    assert!(matches!(Notice::read(&mut server).unwrap(), Notice::Welcome { .. }));
    server
}

fn start_new(folder: &str) -> Request {
    Request::StartNew { tag: 7, folder: folder.into() }
}

fn numbers(path: &Path) -> Vec<u32> {
    let records = Reader::open(path).unwrap().records(0, 1_000_000).unwrap();
    records.iter().map(|record| u32::from_be_bytes(record.bytes.as_slice().try_into().unwrap())).collect()
}

fn incidents(path: &Path) -> Vec<IncidentKind> {
    Reader::open(path).unwrap().incidents().unwrap().iter().map(|incident| incident.kind).collect()
}

#[test]
fn nothing_is_lost_between_two_sessions() {
    let folder = Folder::new("between");
    let mut recorder = Recorder::start(&folder, 0, 9);
    let mut server = join(&recorder);
    let from = spacecraft(&recorder);
    let sender = std::thread::spawn(move || {
        for i in 0..8_000u32 {
            from.send(&i.to_be_bytes()).unwrap();
            sleep(Duration::from_micros(400));
        }
    });
    let mut sessions = vec![recorder.session.clone()];
    for _ in 0..3 {
        // Names have whole seconds.
        sleep(Duration::from_millis(1_050));
        let (session, _, result) = ask(&mut server, &start_new(""));
        result.unwrap();
        sessions.push(session.unwrap());
    }
    sender.join().unwrap();
    sleep(Duration::from_millis(300));
    recorder.stop();
    let all: Vec<u32> = sessions.iter().flat_map(|session| numbers(session)).collect();
    assert_eq!(all, (0..8_000).collect::<Vec<_>>());
    for session in &sessions {
        assert!(!numbers(session).is_empty());
        assert_eq!(incidents(session), [IncidentKind::Started, IncidentKind::Stopped]);
        assert_eq!(Reader::open(session).unwrap().damage().unwrap(), Vec::<String>::new());
    }
}

#[test]
fn a_stop_keeps_nothing_but_the_link_goes_on() {
    let folder = Folder::new("stop");
    let target = UdpSocket::bind((SPACECRAFT, 0)).unwrap();
    target.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    let mut recorder = Recorder::start(&folder, 0, target.local_addr().unwrap().port());
    let mut server = join(&recorder);
    let from = spacecraft(&recorder);
    from.send(&1u32.to_be_bytes()).unwrap();
    assert_eq!(next_records(&mut server)[0].id, 1);
    ask(&mut server, &Request::StopRecording { tag: 7 }).2.unwrap();
    from.send(&2u32.to_be_bytes()).unwrap();
    // Shown, with a number of its own.
    assert_eq!(next_records(&mut server)[0].id, 2);
    Request::Send { tag: 1, bytes: vec![1, 2] }.write(&mut server).unwrap();
    assert_eq!(target.recv(&mut [0; 10]).unwrap(), 2);
    let status = loop {
        if let Notice::Status(status) = Notice::read(&mut server).unwrap() {
            break status;
        }
    };
    assert!(status.is_stopped && !status.is_recording);
    assert_eq!(numbers(&recorder.session), [1]);
    assert_eq!(incidents(&recorder.session), [IncidentKind::Started, IncidentKind::Stopped]);
    sleep(Duration::from_millis(1_050));
    let next = ask(&mut server, &start_new("")).0.unwrap();
    from.send(&3u32.to_be_bytes()).unwrap();
    assert_eq!(next_records(&mut server)[0].id, 1);
    assert_eq!(numbers(&next), [3]);

    // Whoever restarts the recorder wants it to record.
    sleep(Duration::from_millis(1_050));
    ask(&mut server, &Request::StopRecording { tag: 7 }).2.unwrap();
    recorder.kill();
    let again = Recorder::start(&folder, 0, 9);
    assert_ne!(again.session, next);
    spacecraft(&again).send(&4u32.to_be_bytes()).unwrap();
    sleep(Duration::from_millis(300));
    assert_eq!(numbers(&again.session), [4]);
}

#[test]
fn another_folder_is_remembered_but_never_in_the_way() {
    let folder = Folder::new("folder");
    let other = folder.0.join("other place");
    let mut recorder = Recorder::start(&folder, 0, 9);
    let mut server = join(&recorder);
    sleep(Duration::from_millis(1_050));
    for wrong in ["relative/path", "/proc/firstbeep"] {
        let (session, _, result) = ask(&mut server, &start_new(wrong));
        assert!(session.is_none() && result.is_err(), "{wrong}");
    }
    // The present session was not touched.
    spacecraft(&recorder).send(&1u32.to_be_bytes()).unwrap();
    assert_eq!(next_records(&mut server)[0].id, 1);
    let session = ask(&mut server, &start_new(other.to_str().unwrap())).0.unwrap();
    assert_eq!(session.parent().unwrap(), other);
    recorder.kill();
    let mut recorder = Recorder::start(&folder, 0, 9);
    assert_eq!(recorder.session, session, "it was cut off, so it is continued");
    recorder.stop();
    // A disk that was taken out.
    std::fs::rename(&other, folder.0.join("elsewhere")).unwrap();
    sleep(Duration::from_millis(1_050));
    let recorder = Recorder::start(&folder, 0, 9);
    assert_eq!(recorder.session.parent().unwrap(), folder.0);
    assert!(!other.exists());
}

#[test]
fn an_imported_recording_is_never_written_to() {
    let folder = Folder::new("imported");
    let mut recorder = Recorder::start(&folder, 0, 9);
    recorder.kill();
    let imported = folder.0.join("9999-12-31T000000Z-imported.db");
    std::fs::copy(&recorder.session, &imported).unwrap();
    assert_eq!(Recorder::start(&folder, 0, 9).session, recorder.session);
}
