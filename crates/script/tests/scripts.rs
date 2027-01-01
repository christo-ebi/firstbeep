//! Scripts against the simulated spacecraft, on a clock that runs fast.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "a test may stop at the first surprise"
)]

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;

use firstbeep_core::ground::Ground;
use firstbeep_core::run::{TestLine, Verdict};
use firstbeep_script::{Host, list, run};
use firstbeep_sim::Simulator;

const START: f64 = 1_798_621_200.0;

#[derive(Default)]
struct Said {
    lines: RefCell<Vec<TestLine>>,
    now: Cell<f64>,
}

struct Fast {
    said: Rc<Said>,
    /// When a person presses Stop, in seconds. The last one comes first.
    stops: RefCell<Vec<f64>>,
    answers: Option<bool>,
    breaks_after: f64,
}

impl Host for Fast {
    fn now(&self) -> f64 {
        START + self.said.now.get()
    }
    fn pause(&self) {
        self.said.now.set(self.said.now.get() + 0.05);
    }
    fn tell(&self, line: TestLine) {
        self.said.lines.borrow_mut().push(line);
    }
    fn take_stop(&self) -> bool {
        let mut stops = self.stops.borrow_mut();
        stops.pop_if(|at| *at < self.said.now.get()).is_some()
    }
    fn answer(&self) -> Option<bool> {
        self.answers.filter(|_| matches!(self.said.lines.borrow().last(), Some(TestLine::Asked(_))))
    }
    fn problem(&self) -> Option<String> {
        (self.said.now.get() > self.breaks_after).then(|| "The recorder is gone".into())
    }
}

struct Result {
    verdict: Verdict,
    /// Why it ended.
    note: String,
    steps: Vec<(Option<bool>, u32, String)>,
    seconds: f64,
}

fn play(body: &str, change: impl FnOnce(&mut Fast)) -> Result {
    let folder = Folder::new(body);
    let said = Rc::new(Said::default());
    let mut host = Fast { said: said.clone(), stops: RefCell::default(), answers: None, breaks_after: f64::INFINITY };
    change(&mut host);
    let ground = Ground::new(Box::new(Simulator::new(START)), START);
    let verdict = run(&folder.0, "a.star", "test_a", ground, Box::new(host)).unwrap();
    let lines = said.lines.borrow();
    let Some(TestLine::Ended { note, verdict: told }) = lines.last() else { panic!("no end") };
    assert_eq!(*told, verdict);
    let steps = lines.iter().filter_map(|line| match line {
        TestLine::Step { mark, line, text, note } => Some((*mark, *line, format!("{text}: {note}"))),
        _ => None,
    });
    Result { verdict, note: note.clone(), steps: steps.collect(), seconds: said.now.get() }
}

fn test(body: &str) -> Result {
    play(body, |_| {})
}

struct Folder(PathBuf);

impl Folder {
    fn new(text: &str) -> Folder {
        let unique = format!("{}-{:?}", std::process::id(), std::thread::current().id());
        let folder = std::env::temp_dir().join(format!("firstbeep-script-{unique}"));
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("a.star"), text).unwrap();
        Folder(folder)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn a_heater_is_switched_and_draws_current() {
    let result = test(
        r#"
def test_a():
    "EPS-REQ-0121: the heater draws current"
    before = tm("EPS.BUS_I")
    send("EPS.SET_HEATER", state="ON")
    expect("EPS.HEATER", equals="ON")
    expect("EPS.BUS_I", above=before + 0.2, within=20)
    if tm("EPS.HEATER") != "ON":
        fail("the state is text")
    log(f"it was {before}")
"#,
    );
    assert_eq!((result.verdict, result.note.as_str()), (Verdict::Passed, ""), "{:?}", result.steps);
    let [send, state, current, log] = &result.steps[..] else { panic!("{:?}", result.steps) };
    assert!(send.0 == Some(true) && send.1 == 5 && send.2.contains("Send EPS.SET_HEATER state=ON: Completed in"));
    assert!(state.2.contains("heater") && current.2.contains("above"), "{state:?} {current:?}");
    assert_eq!((log.0, log.2.starts_with("it was 1.")), (None, true), "{log:?}");
}

#[test]
fn what_is_not_as_expected_fails_with_its_line() {
    let result = test("def test_a():\n    expect(\"EPS.BUS_V\", below=5, within=8)\n    log(\"never\")\n");
    assert_eq!((result.verdict, result.steps.len()), (Verdict::Failed, 1));
    assert!(result.note.starts_with("Line 2: Expect Bus voltage below 5") && result.note.contains("Still 28"));
    assert!((8.0..9.0).contains(&result.seconds), "{}", result.seconds);
    // Nothing comes from a subsystem that is not there.
    let result = test("def test_a():\n    tm(\"PLD.SENS_T\", within=5)\n");
    assert!(result.verdict == Verdict::Failed && result.note.contains("No value arrived"), "{}", result.note);
}

#[test]
fn a_command_that_fails_ends_the_test() {
    let result = test("def test_a():\n    send(\"PLD.SELF_TEST\")\n    log(\"never\")\n");
    assert_eq!((result.verdict, result.steps.len()), (Verdict::Failed, 1), "{:?}", result.steps);
}

#[test]
fn a_refusal_can_be_what_is_wanted() {
    let refused = r#"
def test_a():
    send("OBC.SET_MODE", mode="SAFE", critical=True)
    send("ADC.SET_WHEEL_SPEED", speed=1000, refused=True)
"#;
    let result = test(refused);
    assert_eq!(result.verdict, Verdict::Passed, "{:?}", result.steps);
    assert!(result.steps[1].2.contains("Refused, as it should be"));
    // The other way round: it is carried out, but should not be.
    let result = test("def test_a():\n    send(\"OBC.PING\", refused=True)\n");
    assert!(result.verdict == Verdict::Failed && result.note.contains("should have been refused"));
}

#[test]
fn a_critical_command_is_not_sent_by_mistake() {
    let result = test("def test_a():\n    send(\"OBC.SET_MODE\", mode=\"SAFE\")\n");
    assert_eq!((result.verdict, result.steps.len()), (Verdict::Broken, 0));
    assert!(result.note.contains("Line 2") && result.note.contains("critical=True"), "{}", result.note);
}

#[test]
fn an_event_is_found_by_its_text() {
    let result =
        test("def test_a():\n    send(\"EPS.SET_HEATER\", state=\"ON\")\n    event(\"no such thing\", within=3)\n");
    assert!(result.verdict == Verdict::Failed && result.note.contains("No such event in 3 s"), "{}", result.note);
}

#[test]
fn stop_works_at_any_moment() {
    for body in ["wait(1000)", "expect(\"EPS.BUS_V\", below=5, within=1000)", "ask(\"Is it on?\")"] {
        let result = play(&format!("def test_a():\n    {body}\n"), |host| host.stops = vec![2.0].into());
        assert_eq!((result.verdict, result.seconds < 2.2), (Verdict::Stopped, true), "{body}");
    }
    // Also while the script only calculates.
    let endless = "def test_a():\n    wait(3)\n    for i in range(1000000000):\n        i * i\n";
    assert_eq!(play(endless, |host| host.stops = vec![2.0].into()).verdict, Verdict::Stopped);
    let endless = "def test_a():\n    for i in range(1000000000):\n        i * i\n";
    assert_eq!(play(endless, |host| host.stops = vec![-1.0].into()).verdict, Verdict::Stopped);
}

#[test]
fn a_script_cannot_use_up_the_computer() {
    let result = test("def test_a():\n    x = []\n    for i in range(100000000):\n        x.append(str(i))\n");
    assert_eq!(result.verdict, Verdict::Broken, "{}", result.note);
    let result = test("def f(n):\n    return f(n + 1)\n\ndef test_a():\n    f(0)\n");
    assert_eq!(result.verdict, Verdict::Broken, "{}", result.note);
}

#[test]
fn a_mistake_in_the_script_is_not_a_fault_of_the_spacecraft() {
    for (body, reason) in [
        ("undefined_name()", "undefined_name"),
        ("send(\"EPS.NOTHING\")", "No command called EPS.NOTHING"),
        ("expect(\"EPS.BUS_V\")", "above=, below= or equals="),
        ("expect(\"EPS.HEATER\", equals=\"WARM\")", "OFF, ON"),
        ("1 / 0", "ivi"),
    ] {
        let result = test(&format!("def test_a():\n    {body}\n"));
        assert_eq!(result.verdict, Verdict::Broken, "{body}: {}", result.note);
        assert!(result.note.contains(reason) && result.note.contains("Line 2"), "{body}: {}", result.note);
    }
}

#[test]
fn a_person_is_asked() {
    let script = "def test_a():\n    if not ask(\"Is the lamp on?\"):\n        fail(\"the lamp is off\")\n";
    assert_eq!(play(script, |host| host.answers = Some(true)).verdict, Verdict::Passed);
    let result = play(script, |host| host.answers = Some(false));
    assert!(result.verdict == Verdict::Failed && result.note.contains("the lamp is off"));
}

#[test]
fn tidying_up_happens_however_the_test_ends() {
    let script = |body: &str| {
        format!(
            "def test_a():\n    send(\"EPS.SET_HEATER\", state=\"ON\")\n    {body}\n\ndef after():\n    send(\"EPS.SET_HEATER\", state=\"OFF\")\n"
        )
    };
    for (body, verdict) in [("pass", Verdict::Passed), ("fail(\"no\")", Verdict::Failed), ("1 / 0", Verdict::Broken)] {
        let result = test(&script(body));
        assert_eq!(result.verdict, verdict, "{}", result.note);
        let last = result.steps.last().unwrap();
        assert!(last.0 == Some(true) && last.2.contains("state=OFF"), "{body}: {:?}", result.steps);
    }
    // Also after a stop, unless that is stopped too.
    let slow = script("wait(100)").replace("def after():\n", "def after():\n    wait(5)\n");
    let result = play(&slow, |host| host.stops = vec![9.0].into());
    assert!(result.verdict == Verdict::Stopped && result.steps.last().unwrap().2.contains("state=OFF"));
    let result = play(&slow, |host| host.stops = vec![11.0, 9.0].into());
    assert!(result.verdict == Verdict::Stopped && result.steps.last().unwrap().2.contains("Tidying up"));
    // If tidying up fails, the test has not passed.
    let result = test("def test_a():\n    pass\n\ndef after():\n    fail(\"still on\")\n");
    assert!(result.verdict == Verdict::Failed && result.note.contains("tidying up"), "{}", result.note);
}

#[test]
fn a_lost_connection_is_no_verdict_about_the_spacecraft() {
    let result = play("def test_a():\n    wait(60)\n", |host| host.breaks_after = 5.0);
    assert_eq!((result.verdict, result.note.as_str()), (Verdict::Interrupted, "The recorder is gone"));
}

#[test]
fn only_listed_scripts_can_be_run() {
    let folder = Folder::new("def test_a():\n    pass\n");
    assert_eq!(list(&folder.0).len(), 1);
    for (file, test) in [("../a.star", "test_a"), ("b.star", "test_a"), ("a.star", "after"), ("a.star", "")] {
        let host = Fast { said: Rc::default(), stops: RefCell::default(), answers: None, breaks_after: 9.0 };
        let ground = Ground::new(Box::new(Simulator::new(START)), START);
        assert!(run(&folder.0, file, test, ground, Box::new(host)).is_err(), "{file} {test}");
    }
}
