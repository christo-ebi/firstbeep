//! What can be done with recordings, with a real server and recorder.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    reason = "a test may stop at the first surprise"
)]

mod bench;

use std::thread::sleep;
use std::time::{Duration, Instant};

use bench::{Bench, MISSION, end, is};
use firstbeep_link::Reader;
use firstbeep_link::web::{FromScreen, ToScreen, VERSION};

/// Names of sessions have whole seconds.
const NEXT_NAME: Duration = Duration::from_millis(1_050);

/// Does something that has to work.
fn change(bench: &Bench, method: &str, path: &str, body: &str) {
    let (head, answer) = bench.request(method, path, "", body.as_bytes());
    assert!(head.contains(" 204 "), "{path}: {head} {}", String::from_utf8_lossy(&answer));
}

/// Tries something that has to be refused, and returns why.
fn refusal(bench: &Bench, method: &str, path: &str, extra: &str, body: &[u8]) -> String {
    let (head, answer) = bench.request(method, path, extra, body);
    assert!([" 403 ", " 404 ", " 409 "].iter().any(|code| head.contains(code)), "{path}: {head}");
    String::from_utf8(answer).unwrap()
}

/// How things are, by name, and the cells of each recording.
struct List {
    facts: String,
    recordings: Vec<Vec<String>>,
}

impl List {
    fn fact(&self, name: &str) -> &str {
        self.facts.lines().find_map(|line| line.strip_prefix(name)?.strip_prefix('\t')).unwrap()
    }
}

fn list(bench: &Bench) -> List {
    let text = String::from_utf8(bench.get("/recordings.txt", "").1).unwrap();
    let (facts, recordings) = text.split_once("\n\n").unwrap();
    let cells = |line: &str| line.split('\t').map(String::from).collect();
    List { facts: facts.into(), recordings: recordings.lines().map(cells).collect() }
}

fn started(name: &str) -> (Bench, bench::Screen, String) {
    let bench = Bench::new(name);
    bench.receive_command();
    let (mut screen, welcome) = bench.join("", 0);
    bench.send_telemetry(1);
    screen.records_until(is(1));
    sleep(NEXT_NAME);
    (bench, screen, welcome.session)
}

#[test]
fn a_new_recording_has_a_name_and_every_screen_changes_to_it() {
    let (bench, mut screen, first) = started("new");
    change(&bench, "POST", "/recordings/start", "Thermal\trun\n");
    // The screen is let go, and joins the new one.
    while screen.next().is_some() {}
    let (mut screen, welcome) = bench.join(&first, 9);
    assert_ne!(welcome.session, first);
    bench.send_telemetry(2);
    let records = screen.records_until(is(2));
    assert_eq!(records[0].id, 1);
    let list = list(&bench);
    assert_eq!((list.fact("present"), list.fact("state")), (welcome.session.as_str(), "recording"));
    let [new, old] = &list.recordings[..] else { panic!("{:?}", list.recordings) };
    assert_eq!([&new[0], &new[6], &new[7], &new[8]], [&welcome.session, "1", "Thermal run", "Test"]);
    assert_eq!([&old[0], &old[6], &old[7]], [&first, "0", ""]);
    // Each keeps the mission file, so that it can be read by itself.
    let kept = Reader::open(&bench.folder.join(&welcome.session)).unwrap().file("mission.kdl").unwrap();
    assert_eq!(kept.unwrap(), MISSION.as_bytes());
    // Nothing is sent again because of it.
    bench.spacecraft.set_read_timeout(Some(Duration::from_millis(300))).unwrap();
    assert!(bench.spacecraft.recv(&mut [0; 10]).is_err());
}

#[test]
fn after_a_stop_screens_go_on_and_can_still_join() {
    let (bench, mut screen, first) = started("stop");
    change(&bench, "POST", "/recordings/stop", "");
    screen.state_where(|state| state.is_stopped && !state.is_recording && state.has_recorder);
    bench.send_telemetry(2);
    let last = screen.records_until(is(2)).last().unwrap().id;
    // Would wait for ever if it were promised records that nobody has kept.
    let (mut late, welcome) = bench.join("", 0);
    assert_eq!((welcome.session.as_str(), welcome.last), (first.as_str(), last - 1));
    late.records_until(is(1));
    bench.send_telemetry(3);
    late.records_until(is(3));
    late.tell(&FromScreen::Command { tag: 1, at: 0, line: "EPS.PING".into() });
    assert!(!bench.receive_command().is_empty());
    late.tell(&FromScreen::RunTest { tag: 2, at: 0, file: "a.star".into(), test: "test_a".into() });
    let refused = loop {
        if let Some(ToScreen::Answer { tag: 2, result }) = late.next() {
            break result.unwrap_err();
        }
    };
    assert!(refused.contains("no evidence"), "{refused}");
    assert_eq!(list(&bench).fact("state"), "stopped");
    change(&bench, "POST", "/recordings/start", "");
    assert_eq!(list(&bench).fact("state"), "recording");
}

#[test]
fn a_recording_survives_being_downloaded_and_imported() {
    let (bench, _screen, first) = started("copy");
    // While it is being recorded.
    let (head, copy) = bench.get(&format!("/recordings/{first}"), "");
    assert!(head.contains("attachment") && head.contains("no-store"), "{head}");
    change(&bench, "POST", &format!("/recordings/{first}/title"), "Run 1");
    let (head, answer) = bench.request("POST", "/recordings/import", "", &copy);
    assert!(head.contains(" 204 "), "{head} {}", String::from_utf8_lossy(&answer));
    let list = list(&bench);
    let imported = list.recordings.iter().find(|r| r[0].contains("-imported.db")).unwrap();
    let original = list.recordings.iter().find(|r| r[0] == first).unwrap();
    assert_eq!((&imported[1..4], original[7].as_str()), (&original[1..4], "Run 1"));
    let read = |name: &str| Reader::open(&bench.folder.join(name)).unwrap().records(0, 100).unwrap();
    assert_eq!(read(&imported[0]), read(&first));

    let mut past = bench.connect(&[]).unwrap();
    past.tell(&FromScreen::Open { version: VERSION, session: imported[0].clone(), skip: 0 });
    assert!(matches!(past.next(), Some(ToScreen::Welcome(welcome)) if welcome.is_past));

    let mut broken = copy.clone();
    let middle = broken.len() / 2;
    broken[middle..].fill(0xA5);
    for (file, why) in [(b"hello".as_slice(), "not a FirstBeep"), (&broken, ""), (&copy[..copy.len() / 2], "")] {
        assert!(refusal(&bench, "POST", "/recordings/import", "", file).contains(why));
    }
    // A file with a program of its own.
    let path = bench.folder.join("trap");
    std::fs::write(&path, &copy).unwrap();
    let trap = rusqlite::Connection::open(&path).unwrap();
    trap.execute_batch("CREATE TRIGGER t AFTER INSERT ON file BEGIN DELETE FROM record; END").unwrap();
    drop(trap);
    refusal(&bench, "POST", "/recordings/import", "", &std::fs::read(&path).unwrap());
    assert!(leftovers(&bench).is_empty());
}

/// Files that should have been gone by now.
fn leftovers(bench: &Bench) -> Vec<String> {
    let files = std::fs::read_dir(&bench.folder).unwrap();
    let names = files.map(|file| file.unwrap().file_name().into_string().unwrap());
    names.filter(|name| name.contains("firstbeep-tmp")).collect()
}

#[test]
fn tables_can_be_downloaded() {
    let (bench, mut screen, first) = started("tables");
    screen.tell(&FromScreen::Command { tag: 1, at: 0, line: "EPS.PING".into() });
    // It is stored before it is sent.
    bench.receive_command();
    let (head, body) = bench.get(&format!("/recordings/{first}/commands.csv"), "");
    let text = String::from_utf8(body).unwrap();
    assert!(head.contains("-commands.csv") && head.contains("text/csv"), "{head}");
    assert!(text.starts_with("sent_utc,") && text.contains("EPS.PING"), "{text}");
    refusal(&bench, "GET", &format!("/recordings/{first}/passwords.csv"), "", &[]);
    assert!(leftovers(&bench).is_empty());
}

#[test]
fn only_old_recordings_can_be_deleted() {
    let (bench, _screen, first) = started("delete");
    let address = format!("/recordings/{first}");
    assert!(refusal(&bench, "DELETE", &address, "", &[]).contains("in use"));
    change(&bench, "POST", "/recordings/start", "");
    change(&bench, "POST", &format!("{address}/title"), "Old");
    assert!(list(&bench).recordings.iter().any(|r| r[0] == first && r[7] == "Old"));
    for name in ["mission.kdl", "..%2Fmission.kdl", "none.db"] {
        refusal(&bench, "DELETE", &format!("/recordings/{name}"), "", &[]);
    }
    change(&bench, "DELETE", &address, "");
    assert!(list(&bench).recordings.iter().all(|r| r[0] != first));
    let left = std::fs::read_dir(&bench.folder).unwrap().map(|f| f.unwrap().file_name().into_string().unwrap());
    assert!(left.into_iter().all(|name| !name.starts_with(&first)), "and its journal");
    assert!(bench.folder.join("mission.kdl").exists());
}

#[test]
fn another_folder_is_used_at_once_and_after_a_restart() {
    let (mut bench, _screen, first) = started("folder");
    let other = bench.folder.join("other");
    for wrong in ["here", "", "/proc/none"] {
        refusal(&bench, "POST", "/recordings/folder", "", wrong.as_bytes());
    }
    assert_eq!(list(&bench).fact("present"), first);
    change(&bench, "POST", "/recordings/folder", other.to_str().unwrap());
    let now = list(&bench);
    assert_eq!((now.fact("folder"), now.recordings.len()), (other.to_str().unwrap(), 1));
    assert!(now.fact("free").parse::<u64>().unwrap() > 0);
    end(&mut bench.recorder);
    end(&mut bench.server);
    std::fs::rename(&other, bench.folder.join("taken out")).unwrap();
    bench.start_recorder();
    bench.start_server();
    bench.join("", 0);
    let now = list(&bench);
    assert_eq!((now.fact("folder"), now.fact("missing")), (bench.folder.to_str().unwrap(), other.to_str().unwrap()));
}

#[test]
fn others_can_look_but_change_nothing() {
    let (bench, _screen, first) = started("others");
    let rename = format!("/recordings/{first}/title");
    let address = format!("/recordings/{first}");
    let all = [
        ("POST", "/recordings/start"),
        ("POST", "/recordings/stop"),
        ("POST", "/recordings/folder"),
        ("POST", "/recordings/import"),
        ("POST", rename.as_str()),
        ("DELETE", address.as_str()),
    ];
    for (method, path) in all {
        for from in ["X-Forwarded-For: 100.1.2.3\r\n", "Origin: http://evil.example\r\n"] {
            assert!(refusal(&bench, method, path, from, b"/tmp/x").contains("can only look"), "{method} {path}");
        }
    }
    let (_, body) = bench.get("/recordings.txt", "X-Forwarded-For: 100.1.2.3\r\n");
    let text = String::from_utf8(body).unwrap();
    assert!(text.contains("can-change\t0") && text.contains("can-move\t0") && text.contains(&first));
}

#[test]
fn a_recorder_that_ends_leaves_nobody_waiting() {
    let (mut bench, _screen, _) = started("gone");
    end(&mut bench.recorder);
    let begin = Instant::now();
    refusal(&bench, "POST", "/recordings/stop", "", &[]);
    assert!(begin.elapsed() < Duration::from_secs(2));
}
