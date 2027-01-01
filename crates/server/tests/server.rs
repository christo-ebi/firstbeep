//! The server with a real recorder. Both programs, real sockets.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    reason = "a test may stop at the first surprise"
)]

mod bench;

use std::time::Duration;

use bench::{Bench, MISSION, are_consecutive, end, is};
use firstbeep_link::web::{FromScreen, ToScreen, VERSION};
use firstbeep_link::{Record, RecordKind};

#[test]
fn every_screen_sees_the_same_records_and_commands() {
    let bench = Bench::new("same");
    // Asked for by the mission file, once the link is up.
    assert_eq!(bench.receive_command(), [0x18, 0x80, 0xC0, 0, 0, 1, 2, 3]);
    bench.send_telemetry(1);
    let (mut a, welcome) = bench.join("", 0);
    assert!(welcome.can_command && !welcome.is_past && welcome.mission == MISSION);
    let (mut b, _) = bench.join("", 0);
    bench.send_telemetry(2);
    let (from_a, from_b) = (a.records_until(is(2)), b.records_until(is(2)));
    assert_eq!(from_a, from_b);
    assert!(are_consecutive(&from_a) && from_a[1].kind == RecordKind::Command);

    a.tell(&FromScreen::Command { tag: 5, at: 0, line: "EPS.PING".into() });
    let mut early = vec![];
    let packet = loop {
        match a.next().unwrap() {
            ToScreen::Answer { tag: 5, result } => break result.unwrap(),
            ToScreen::State(_) | ToScreen::Alerts(_) => {}
            // On a busy computer, this can overtake the answer.
            ToScreen::Records(records) => early.extend(records),
            other => panic!("{other:?}"),
        }
    };
    assert_eq!(bench.receive_command(), packet);
    let is_command = |record: &Record| record.kind == RecordKind::Command;
    if !early.iter().any(is_command) {
        early.extend(a.records_until(is_command));
    }
    for records in [early, b.records_until(is_command)] {
        assert_eq!(records.last().unwrap().bytes, packet);
    }
    a.tell(&FromScreen::Command { tag: 6, at: 0, line: "EPS.NOTHING".into() });
    a.tell(&FromScreen::Note { bytes: b"EPS\nhello".to_vec() });
    let refused = loop {
        if let ToScreen::Answer { tag, result } = a.next().unwrap() {
            break (tag, result.is_err());
        }
    };
    assert_eq!(refused, (6, true));
    assert_eq!(b.records_until(|r| r.kind == RecordKind::Note).last().unwrap().bytes, b"EPS\nhello");
}

#[test]
fn others_can_only_look_and_other_pages_are_turned_away() {
    let bench = Bench::new("access");
    bench.receive_command();
    bench.join("", 0);
    let mut phone = bench.connect(&[("x-forwarded-for", "100.1.2.3")]).unwrap();
    phone.tell(&FromScreen::Join { version: VERSION, session: String::new(), after: 0 });
    let Some(ToScreen::Welcome(welcome)) = phone.next() else { panic!("no welcome") };
    assert!(!welcome.can_command);
    phone.tell(&FromScreen::Command { tag: 1, at: 0, line: "EPS.PING".into() });
    phone.tell(&FromScreen::Raw { tag: 2, at: 0, bytes: vec![0x19, 0x01, 0xC0, 0, 0, 1, 0, 0] });
    for wanted in [1, 2] {
        let problem = loop {
            if let ToScreen::Answer { tag, result } = phone.next().unwrap() {
                assert_eq!(tag, wanted);
                break result.unwrap_err();
            }
        };
        assert!(problem.contains("can only look"), "{problem}");
    }
    bench.spacecraft.set_read_timeout(Some(Duration::from_millis(300))).unwrap();
    assert!(bench.spacecraft.recv(&mut [0; 10]).is_err(), "nothing was sent");
    let Err(tungstenite::Error::Http(answer)) = bench.connect(&[("origin", "http://evil.example")]) else {
        panic!("another page was let in")
    };
    assert_eq!(answer.status(), 403);
}

#[test]
fn nothing_is_missed_when_the_server_is_killed() {
    let mut bench = Bench::new("killed");
    let (mut screen, welcome) = bench.join("", 0);
    let mut seen = vec![];
    let mut number = 0;
    for _ in 0..5 {
        for _ in 0..50 {
            number += 1;
            bench.send_telemetry(number);
        }
        seen.extend(screen.records_until(is(number)));
        end(&mut bench.server);
        // What was on its way still arrives.
        while screen.next().is_some() {}
        // Nobody is connected, but the recorder goes on.
        for _ in 0..50 {
            number += 1;
            bench.send_telemetry(number);
        }
        bench.start_server();
        (screen, _) = bench.join(&welcome.session, seen.last().map_or(0, |record: &Record| record.id));
    }
    seen.extend(screen.records_until(is(number)));
    let wrong: Vec<_> = seen.windows(2).filter(|pair| pair[1].id != pair[0].id + 1).collect();
    assert!(wrong.is_empty(), "without gaps, and nothing twice: {wrong:?}");
    let telemetry = seen.iter().filter(|record| record.kind == RecordKind::Telemetry).count();
    assert_eq!(telemetry as u32, number);
}

#[test]
fn a_recorder_that_is_gone_is_shown_and_found_again() {
    let mut bench = Bench::new("recorder");
    // What starts the link. Without waiting, the recorder could be gone before.
    bench.receive_command();
    let (mut screen, welcome) = bench.join("", 0);
    screen.state_where(|state| state.has_recorder && state.is_recording);
    end(&mut bench.recorder);
    screen.state_where(|state| !state.has_recorder);
    screen.tell(&FromScreen::Command { tag: 1, at: 0, line: "EPS.PING".into() });
    let problem = loop {
        if let ToScreen::Answer { result, .. } = screen.next().unwrap() {
            break result.unwrap_err();
        }
    };
    assert!(problem.contains("recorder is not running"), "{problem}");
    bench.start_recorder();
    // Until the server has found the recorder, a screen can be made to join again.
    let mut screen = loop {
        let (mut screen, again) = bench.join(&welcome.session, 0);
        assert_eq!(again.session, welcome.session);
        let states = std::iter::from_fn(|| screen.next());
        if states.into_iter().any(|m| matches!(m, ToScreen::State(state) if state.has_recorder)) {
            break screen;
        }
    };
    bench.send_telemetry(7);
    screen.records_until(is(7));
    // What is sent at the start is not sent again.
    let sent = std::iter::from_fn(|| {
        bench.spacecraft.set_read_timeout(Some(Duration::from_millis(200))).unwrap();
        bench.spacecraft.recv(&mut [0; 100]).ok()
    });
    assert_eq!(sent.count(), 0);
    // Unless a person asks for it.
    screen.tell(&FromScreen::StartLink);
    bench.spacecraft.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    assert_eq!(bench.receive_command()[..2], [0x18, 0x80]);
}

#[test]
fn recordings_are_listed_and_can_be_opened() {
    let bench = Bench::new("past");
    // Otherwise it could come at any point between the others.
    bench.receive_command();
    let (mut screen, welcome) = bench.join("", 0);
    (1..=3).for_each(|number| bench.send_telemetry(number));
    let live = screen.records_until(is(3));
    let list = String::from_utf8(bench.get("/recordings.txt", "").1).unwrap();
    assert!(list.contains(&welcome.session) && list.contains("\t5\t"), "{list}");

    let mut past = bench.connect(&[]).unwrap();
    past.tell(&FromScreen::Open { version: VERSION, session: welcome.session.clone(), skip: 0 });
    let Some(ToScreen::Welcome(opened)) = past.next() else { panic!("no welcome") };
    assert!(opened.is_past && !opened.can_command && opened.mission == MISSION);
    assert_eq!((opened.pushed_after, opened.last), (opened.last, live.last().unwrap().id));
    // It asks for as much as it can take at once.
    let mut records = vec![];
    while let Some(part) = past.more(records.last().map_or(opened.shown_after, |r: &Record| r.id), opened.last, 2) {
        assert!(part.len() <= 2);
        records.extend(part);
    }
    assert_eq!(records, live);

    for (session, skip) in [("../mission.kdl", 0), ("none.db", 0), (welcome.session.as_str(), 9_999)] {
        let mut screen = bench.connect(&[]).unwrap();
        screen.tell(&FromScreen::Open { version: VERSION, session: session.into(), skip });
        assert!(matches!(screen.next(), Some(ToScreen::Problem(_))), "{session}");
    }
}

#[test]
fn every_address_of_the_app_gets_the_page() {
    let bench = Bench::new("page");
    for path in ["/", "/index.html", "/subsystem/EPS"] {
        let (head, body) = bench.get(path, "");
        assert!(head.contains("200 OK") && head.contains("no-cache"), "{head}");
        assert!(String::from_utf8_lossy(&body).contains("page"), "{path}");
    }
    let (head, body) = bench.get("/app-1.js", "Accept-Encoding: gzip\r\n");
    assert!(head.contains("immutable") && head.contains("gzip") && body.len() < 200, "{head}");
    assert!(bench.get("/app-2.js", "").0.contains("404"));
    assert!(bench.get("/../mission.kdl", "").0.contains("404"));
}
