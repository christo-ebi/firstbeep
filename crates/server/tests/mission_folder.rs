//! What screens write into the folder of the mission.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    reason = "a test may stop at the first surprise"
)]

mod bench;

use bench::{Bench, MISSION, Screen, end};
use std::path::Path;
use std::time::{Duration, Instant};

use firstbeep_link::Reader;
use firstbeep_link::web::ToScreen;

fn told(screen: &mut Screen, fits: impl Fn(&ToScreen) -> bool) -> ToScreen {
    loop {
        if let Some(message) = Some(screen.next().expect("still connected")).filter(&fits) {
            return message;
        }
    }
}

/// Asks for a change, and returns why it was refused, if it was.
fn change(bench: &Bench, method: &str, path: &str, body: &str) -> Result<(), String> {
    let (head, answer) = bench.request(method, path, "", body.as_bytes());
    if head.contains(" 204 ") { Ok(()) } else { Err(String::from_utf8(answer).unwrap()) }
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_default()
}

#[test]
fn what_the_bench_shows_has_a_file_of_its_own() {
    let two = "param \"BUS_V\" type=\"f32\"; param \"T\" type=\"u8\";";
    let mission = MISSION.replace("param \"BUS_V\" type=\"f32\";", two);
    let mut bench = Bench::new("layout");
    std::fs::write(bench.folder.join("mission.kdl"), &mission).unwrap();
    end(&mut bench.server);
    bench.start_server();
    let file = bench.folder.join("bench.kdl");
    let (mut screen, welcome) = bench.join("", 0);
    assert!(welcome.bench.is_empty() && !file.exists());

    change(&bench, "POST", "/bench", "show \"EPS\" \"T\"\n").unwrap();
    let saved = read(&file);
    assert!(saved.ends_with("show \"EPS\" \"T\"\n"), "{saved}");
    assert_eq!(told(&mut screen, |m| matches!(m, ToScreen::Bench(_))), ToScreen::Bench(saved.clone()));
    // The mission file is never touched.
    assert_eq!(read(&bench.folder.join("mission.kdl")), mission);
    // Whoever comes later gets it at once, and it stays with the recording.
    assert_eq!(bench.join("", 0).1.bench, saved);
    let session = bench.folder.join(&welcome.session);
    let until = Instant::now() + Duration::from_secs(3);
    while Reader::open(&session).unwrap().file("bench.kdl").unwrap().unwrap_or_default() != saved.as_bytes() {
        assert!(Instant::now() < until);
    }

    std::fs::write(&file, format!("{saved}// by hand\n")).unwrap();
    assert!(change(&bench, "POST", "/bench", "show \"EPS\" \"BUS_V\"\n").unwrap_err().contains("changed by hand"));
    assert!(read(&file).contains("by hand"));
    end(&mut bench.server);
    bench.start_server();
    bench.join("", 0);
    assert!(change(&bench, "POST", "/bench", "XYZ \" } subsystem").is_err());
    // Everything again: no file is needed for that.
    change(&bench, "POST", "/bench", "").unwrap();
    assert!(!file.exists());
}

#[test]
fn a_broken_bench_file_keeps_nobody_from_working() {
    let mut bench = Bench::new("layout-broken");
    std::fs::write(bench.folder.join("bench.kdl"), "show \"EPS\" \"GONE\" {{{").unwrap();
    end(&mut bench.server);
    bench.start_server();
    assert_eq!(bench.join("", 0).1.mission.trim_end(), MISSION.trim_end());
}

#[test]
fn runsheets_are_files_that_nobody_loses() {
    let bench = Bench::new("runsheets");
    let (mut screen, _) = bench.join("", 0);
    let folder = bench.folder.join("runsheets");
    let list = || String::from_utf8(bench.get("/runsheets.txt", "").1).unwrap();
    assert_eq!(list(), "");
    change(&bench, "POST", "/runsheets/first.txt", "\u{1e}runsheet: First\nEPS.PING\n").unwrap();
    told(&mut screen, |m| matches!(m, ToScreen::RunsheetsChanged));
    std::fs::write(folder.join("by hand.txt"), "wait 1s\n").unwrap();
    assert_eq!(list(), "by hand.txt\nwait 1s\n\u{1e}first.txt\nrunsheet: First\nEPS.PING\n");

    // Two people change the same one: the second is told.
    let first = "runsheet: First\nEPS.PING\n";
    change(&bench, "POST", "/runsheets/first.txt", &format!("{first}\u{1e}runsheet: A\n")).unwrap();
    let refused = change(&bench, "POST", "/runsheets/first.txt", &format!("{first}\u{1e}runsheet: B\n")).unwrap_err();
    assert!(refused.contains("someone else"), "{refused}");
    assert!(change(&bench, "DELETE", "/runsheets/first.txt", first).is_err());
    // A new one does not replace an old one.
    assert!(change(&bench, "POST", "/runsheets/first.txt", "\u{1e}runsheet: C\n").is_err());

    let renamed = "/runsheets/second.txt?was=first.txt";
    change(&bench, "POST", renamed, "runsheet: A\n\u{1e}runsheet: Second\n").unwrap();
    assert_eq!(
        (read(&folder.join("second.txt")), folder.join("first.txt").exists()),
        ("runsheet: Second\n".into(), false)
    );
    assert!(change(&bench, "POST", "/runsheets/by%20hand.txt?was=second.txt", "runsheet: Second\n\u{1e}x\n").is_err());
    change(&bench, "DELETE", "/runsheets/second.txt", "runsheet: Second\n").unwrap();
    assert_eq!(list(), "by hand.txt\nwait 1s\n");

    for name in ["..%2Fmission.kdl", "..%2Fx.txt", ".hidden.txt", "a.star", "a%0Ab.txt"] {
        assert!(change(&bench, "POST", &format!("/runsheets/{name}"), "\u{1e}text").is_err(), "{name}");
    }
    assert_eq!(read(&bench.folder.join("mission.kdl")), MISSION);
}

#[test]
fn only_those_who_may_command_can_write() {
    let bench = Bench::new("folder-access");
    bench.join("", 0);
    for (method, path) in [("POST", "/bench"), ("POST", "/runsheets/a.txt"), ("DELETE", "/runsheets/a.txt")] {
        for from in ["X-Forwarded-For: 100.1.2.3\r\n", "Origin: http://evil.example\r\n"] {
            assert!(bench.request(method, path, from, b"\x1etext").0.contains(" 403 "), "{method} {path}");
        }
    }
    assert!(!bench.folder.join("runsheets").exists());
}
