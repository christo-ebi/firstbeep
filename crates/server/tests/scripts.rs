//! Test scripts that the server runs, and what happens when something breaks.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    reason = "a test may stop at the first surprise"
)]

mod bench;

use std::process::Command;
use std::time::Duration;

use bench::{Bench, Screen, end};
use firstbeep_core::run::{TestLine, Verdict};
use firstbeep_link::RecordKind;
use firstbeep_link::web::{FromScreen, ToScreen};

const SCRIPT: &str = r#"
def test_quick():
    "It says hello"
    log("hello")

def test_slow():
    wait(60)

def test_person():
    if not ask("Is the lamp on?"):
        fail("The lamp is off")
"#;

fn bench(name: &str) -> (Bench, Screen) {
    let bench = Bench::new(name);
    std::fs::create_dir(bench.folder.join("tests")).unwrap();
    std::fs::write(bench.folder.join("tests/a.star"), SCRIPT).unwrap();
    let (mut screen, _) = bench.join("", 0);
    screen.state_where(|state| state.is_recording);
    (bench, screen)
}

fn start(screen: &mut Screen, test: &str) {
    screen.tell(&FromScreen::RunTest { tag: 5, at: 0, file: "a.star".into(), test: test.into() });
}

/// Lines about tests, up to the first that fits.
fn lines_until(screen: &mut Screen, fits: impl Fn(&TestLine) -> bool) -> Vec<TestLine> {
    let line = |r: &firstbeep_link::Record| (r.kind == RecordKind::Test).then(|| TestLine::read(&r.bytes)).flatten();
    let records = screen.records_until(|record| line(record).is_some_and(|line| fits(&line)));
    records.iter().filter_map(line).collect()
}

fn end_of(screen: &mut Screen) -> (Verdict, String) {
    let lines = lines_until(screen, |line| matches!(line, TestLine::Ended { .. }));
    let Some(TestLine::Ended { verdict, note }) = lines.last().cloned() else { panic!("{lines:?}") };
    (verdict, note)
}

fn answer(screen: &mut Screen) -> Result<Vec<u8>, String> {
    loop {
        if let ToScreen::Answer { tag: 5, result } = screen.next().unwrap() {
            return result;
        }
    }
}

/// The program that runs a test of this bench.
fn script_program(bench: &Bench) -> String {
    let mission = bench.folder.join("mission.kdl");
    let found =
        Command::new("pgrep").args(["-f", &format!("firstbeep-script {}", mission.display())]).output().unwrap();
    String::from_utf8(found.stdout).unwrap().trim().to_string()
}

#[test]
fn everyone_sees_a_test_and_its_result() {
    let (bench, mut a) = bench("tests");
    let (mut b, _) = bench.join("", 0);
    let list = String::from_utf8(bench.get("/tests.txt", "").1).unwrap();
    assert!(list.contains("script\ta.star\t\t\n") && list.contains("test\ttest_quick\tIt says hello\n"), "{list}");
    start(&mut a, "test_quick");
    assert_eq!(end_of(&mut a), (Verdict::Passed, String::new()));
    let lines = lines_until(&mut b, |line| matches!(line, TestLine::Ended { .. }));
    assert_eq!(lines.len(), 3, "{lines:?}");
    // The next one can start at once.
    start(&mut a, "test_quick");
    assert_eq!(end_of(&mut a).0, Verdict::Passed);
    start(&mut a, "test_none");
    assert_eq!(end_of(&mut a).0, Verdict::Broken);
}

#[test]
fn one_test_runs_at_a_time_and_can_be_stopped() {
    let (bench, mut screen) = bench("stop");
    start(&mut screen, "test_slow");
    lines_until(&mut screen, |line| matches!(line, TestLine::Started { .. }));
    start(&mut screen, "test_quick");
    assert!(answer(&mut screen).unwrap_err().contains("Another test"));
    // A device that may only look can neither stop it nor start another.
    let mut other = bench.connect(&[("x-forwarded-for", "100.64.0.2")]).unwrap();
    other.tell(&FromScreen::Join { version: firstbeep_link::web::VERSION, session: String::new(), after: 0 });
    start(&mut other, "test_quick");
    assert!(answer(&mut other).unwrap_err().contains("only look"));
    other.tell(&FromScreen::StopTest);
    std::thread::sleep(Duration::from_millis(300));
    assert!(!script_program(&bench).is_empty());
    screen.tell(&FromScreen::StopTest);
    assert_eq!(end_of(&mut screen).0, Verdict::Stopped);
}

#[test]
fn a_person_answers_from_any_screen() {
    let (bench, mut a) = bench("person");
    start(&mut a, "test_person");
    lines_until(&mut a, |line| *line == TestLine::Asked("Is the lamp on?".into()));
    let (mut b, _) = bench.join("", 0);
    b.tell(&FromScreen::AnswerTest { yes: false });
    let (verdict, note) = end_of(&mut a);
    assert!(verdict == Verdict::Failed && note.contains("The lamp is off"), "{note}");
}

#[test]
fn a_script_that_crashes_ends_nothing_but_itself() {
    let (bench, mut screen) = bench("crash");
    start(&mut screen, "test_slow");
    lines_until(&mut screen, |line| matches!(line, TestLine::Started { .. }));
    let program = script_program(&bench);
    assert!(Command::new("kill").args(["-9", &program]).status().unwrap().success(), "{program}");
    let (verdict, note) = end_of(&mut screen);
    assert!(verdict == Verdict::Broken && note.contains("ended by itself"), "{note}");
    start(&mut screen, "test_quick");
    assert_eq!(end_of(&mut screen).0, Verdict::Passed);
}

#[test]
fn a_test_does_not_go_on_without_the_server_or_the_recorder() {
    let (mut bench, mut screen) = bench("lost");
    start(&mut screen, "test_slow");
    lines_until(&mut screen, |line| matches!(line, TestLine::Started { .. }));
    end(&mut bench.server);
    bench.start_server();
    let (mut screen, _) = bench.join("", 0);
    assert_eq!(end_of(&mut screen).0, Verdict::Interrupted);
    assert!(script_program(&bench).is_empty());

    start(&mut screen, "test_slow");
    lines_until(&mut screen, |line| matches!(line, TestLine::Started { .. }));
    end(&mut bench.recorder);
    screen.state_where(|state| !state.has_recorder);
    std::thread::sleep(Duration::from_millis(300));
    assert!(script_program(&bench).is_empty());
    bench.start_recorder();
    let (mut screen, _) = bench.join("", 0);
    let mut ends = 0;
    while ends < 2 {
        let ToScreen::Records(records) = screen.next().unwrap() else { continue };
        let lines = records.iter().filter(|r| r.kind == RecordKind::Test).filter_map(|r| TestLine::read(&r.bytes));
        ends += lines.filter(|line| matches!(line, TestLine::Ended { verdict: Verdict::Interrupted, .. })).count();
    }
}
