//! Reports on made-up recordings, with the simulated spacecraft at the other end.

use std::path::PathBuf;

use firstbeep_core::language::{Runsheet, parse};
use firstbeep_core::run::{ProcedureRun, Run, RunsheetRun, StepResult, Task, TestLine, Verdict};
use firstbeep_core::source::DataSource;
use firstbeep_core::wire::encode_for_link;
use firstbeep_link::record::Incident;
use firstbeep_link::session::Safety;
use firstbeep_link::{IncidentKind, Record, RecordKind, Writer};
use firstbeep_sim::Simulator;

use super::run::{Item, Standing};
use super::{Report, page, read, requirements};

const START: i64 = 1_798_621_200;
const SECOND: i64 = 1_000_000_000;
const DEMO: &str = concat!(
    include_str!("../../../../missions/demo/mission.kdl"),
    include_str!("../../../../missions/demo/tests/procedures.kdl")
);

/// A recording that is being made up.
struct Tape {
    path: PathBuf,
    writer: Writer,
    simulator: Simulator,
    t: i64,
    count: u16,
}

impl Tape {
    fn new(name: &str) -> Tape {
        let path = std::env::temp_dir().join(format!("firstbeep-report-{}-{name}.db", std::process::id()));
        let mut writer = Writer::open(&path).unwrap();
        writer.note(&Incident { t: START * SECOND, kind: IncidentKind::Started, count: 0 }).unwrap();
        writer.keep_file("mission.kdl", START * SECOND, DEMO.as_bytes()).unwrap();
        writer.keep_file("title", START * SECOND, b"First <b>run</b>").unwrap();
        let mut tape = Tape { path, writer, simulator: Simulator::new(START as f64), t: START * SECOND, count: 1 };
        tape.pass(10);
        tape
    }

    fn now(&self) -> f64 {
        self.t as f64 / 1e9
    }

    fn write(&mut self, kind: RecordKind, bytes: Vec<u8>) -> u64 {
        self.t += SECOND / 100;
        let mut record = [Record { id: 0, t: self.t, kind, bytes }];
        self.writer.commit(&mut record, Safety::Program).unwrap();
        record[0].id
    }

    /// Lets time pass. What arrives can be changed on its way, or lost.
    fn pass_with(&mut self, seconds: i64, mut change: impl FnMut(Vec<u8>) -> Option<Vec<u8>>) {
        for _ in 0..seconds * 4 {
            self.t += SECOND / 4;
            for received in self.simulator.receive(self.now()) {
                if let Some(bytes) = change(received.bytes) {
                    self.write(RecordKind::Telemetry, bytes);
                }
            }
        }
    }

    fn pass(&mut self, seconds: i64) {
        self.pass_with(seconds, Some);
    }

    fn command(&mut self, line: &str, by: &str) -> u64 {
        self.write(RecordKind::By, by.into());
        let packet = encode_for_link(&parse(line).unwrap(), self.count, self.now()).unwrap();
        self.count += 1;
        let id = self.write(RecordKind::Command, packet.clone());
        self.simulator.send(&packet, self.now());
        id
    }

    fn test(&mut self, line: TestLine) -> u64 {
        self.write(RecordKind::Test, line.to_bytes())
    }

    fn begin(&mut self, name: &str, about: &str) -> u64 {
        self.test(TestLine::Started { file: "a.star".into(), name: name.into(), about: about.into(), by: "ann".into() })
    }

    fn step(&mut self, mark: Option<bool>, text: &str, note: &str) {
        self.test(TestLine::Step { mark, line: 7, text: text.into(), note: note.into() });
    }

    fn end(&mut self, verdict: Verdict, note: &str) {
        self.test(TestLine::Ended { verdict, note: note.into() });
    }

    fn run(&mut self, run: &Run) -> u64 {
        self.write(RecordKind::Run, run.to_text().into_bytes())
    }

    fn close(&mut self) {
        self.writer.note(&Incident { t: self.t, kind: IncidentKind::Stopped, count: 0 }).unwrap();
        self.writer.finish().unwrap();
    }

    fn report(&self, number: Option<u64>) -> Report {
        read(&self.path, number).unwrap()
    }
}

impl Drop for Tape {
    fn drop(&mut self) {
        for end in ["", "-wal", "-shm"] {
            let _ = std::fs::remove_file(format!("{}{end}", self.path.display()));
        }
    }
}

fn has(item: &Item, remark: &str) -> bool {
    item.remarks.iter().any(|known| known.contains(remark))
}

#[test]
fn a_good_run_has_its_steps_and_commands() {
    let mut tape = Tape::new("good");
    let number = tape.begin("test_heater", "EPS-REQ-0121: the heater draws current");
    tape.command("EPS.SET_HEATER state=ON", "test a.star:test_heater");
    tape.pass(3);
    tape.step(Some(true), "Send EPS.SET_HEATER state=ON", "Completed in 1.0 s");
    tape.test(TestLine::Asked("Is it warm?".into()));
    tape.test(TestLine::Answered(true));
    tape.end(Verdict::Passed, "");
    tape.pass(20);
    tape.close();
    let report = tape.report(None);
    let [item] = &report.items[..] else { panic!("{:?}", report.items) };
    assert_eq!((item.number, item.standing, item.result.as_str()), (number, Standing::Good, "Passed"));
    assert_eq!(item.remarks, Vec::<String>::new());
    assert_eq!(item.steps.len(), 2);
    assert_eq!(item.steps[1].note, "A person answered: yes");
    let [sent] = &item.sent[..] else { panic!("{:?}", item.sent) };
    assert_eq!((sent.text.as_str(), sent.count), ("EPS.SET_HEATER state=ON", Some(1)));
    assert!(sent.is_confirmed && sent.outcome.starts_with("Completed in"), "{}", sent.outcome);
    assert_eq!(report.recording_sum.len(), 64);
    assert_eq!((report.standing(), report.remarks.len()), (Standing::Good, 0));
    let page = page::write(&report);
    assert!(page.contains("EPS-REQ-0121") && page.contains("Verified"));
}

#[test]
fn nothing_that_did_not_pass_is_called_passed() {
    let mut tape = Tape::new("bad");
    for (verdict, note) in [
        (Verdict::Failed, "Line 7: no"),
        (Verdict::Stopped, "Stopped by a person"),
        (Verdict::Broken, "Line 2: x"),
        (Verdict::Interrupted, "The server ended"),
    ] {
        tape.begin("test_a", "A-1: a");
        tape.step(Some(verdict != Verdict::Failed), "Expect", "x");
        tape.end(verdict, note);
    }
    // Two without an end: one that another test follows, and the last one.
    let cut = tape.begin("test_b", "B-1: b");
    tape.command("OBC.PING", "test a.star:test_b");
    tape.begin("test_c", "");
    tape.step(Some(true), "Send", "");
    let report = tape.report(None);
    let results: Vec<_> = report.items.iter().map(|item| (item.standing, item.result.as_str())).collect();
    let open = |text| (Standing::Open, text);
    assert_eq!(
        results,
        [
            (Standing::Bad, "Failed"),
            open("Stopped"),
            open("Script mistake"),
            open("Interrupted"),
            open("Not finished"),
            open("Not finished")
        ]
    );
    assert_eq!(report.headline(), "0 of 6 passed, 1 failed, 5 not concluded");
    // Its command came after the last thing that it said.
    assert_eq!((report.items[4].number, report.items[4].sent.len(), report.items[5].sent.len()), (cut, 1, 0));
    assert!(report.items[4].sent[0].outcome.starts_with("Not known"), "{}", report.items[4].sent[0].outcome);
    // The recording goes on, so there is no checksum, and it says so.
    assert!(report.recording_sum.starts_with("none"));
    assert!(report.remarks.iter().any(|remark| remark.contains("not closed")));
    let page = page::write(&report);
    assert!(!page.contains("✓ Passed") && !page.contains("Verified</span>"));
}

#[test]
fn texts_from_a_recording_are_only_texts() {
    let mut tape = Tape::new("escaped");
    let evil = "<script>alert('1')</script>\"&\u{202e}";
    tape.begin(evil, &format!("X-1: {evil}"));
    tape.command("OBC.PING", evil);
    tape.step(Some(false), evil, evil);
    tape.test(TestLine::Asked(evil.into()));
    tape.write(RecordKind::Note, format!("\n{evil}").into_bytes());
    tape.end(Verdict::Failed, evil);
    let page = page::write(&tape.report(None));
    assert!(!page.contains("<script") && !page.contains("<b>run") && !page.contains('\u{202e}'));
    assert!(page.contains("&lt;script&gt;alert(&#39;1&#39;)&lt;/script&gt;&quot;&amp;"));
    assert!(!page.contains("http://") && !page.contains("https://") && !page.contains("src="));
}

#[test]
fn what_weakens_a_run_is_said() {
    let mut tape = Tape::new("weak");
    tape.begin("test_quiet", "nothing");
    tape.end(Verdict::Passed, "");
    tape.pass(5);
    tape.begin("test_lossy", "");
    tape.command("EPS.PING", "Ann");
    let failed = tape.command("OBC.PING", "test a.star:test_lossy");
    let t = tape.t;
    tape.writer.note(&Incident { t, kind: IncidentKind::NotSent, count: failed }).unwrap();
    tape.writer.note(&Incident { t, kind: IncidentKind::DroppedByQueue, count: 12 }).unwrap();
    tape.writer.note(&Incident { t, kind: IncidentKind::Started, count: 12 }).unwrap();
    // Two packets of an app are lost, and one is damaged.
    let mut seen = 0;
    tape.pass_with(20, |mut bytes| {
        if bytes[..2] == [0x09, 0x01] {
            seen += 1;
            if seen == 2 || seen == 3 {
                return None;
            }
            if seen == 5 {
                *bytes.last_mut().unwrap() ^= 1;
            }
        }
        Some(bytes)
    });
    tape.step(Some(true), "Expect", "");
    tape.writer.skip_id();
    tape.end(Verdict::Passed, "");
    tape.pass(5);
    // The same after a run is none of its business.
    tape.begin("test_after", "");
    tape.step(Some(true), "Expect", "");
    tape.end(Verdict::Passed, "");
    let report = tape.report(None);
    let [quiet, lossy, after] = &report.items[..] else { panic!("{:?}", report.items) };
    assert!(has(quiet, "what was checked"));
    assert!(page::write(&report).contains("2 of 3 with remarks"));
    for remark in [
        "2 packets missing",
        "1 packet arrived damaged",
        "12 datagrams lost",
        "recorder started again",
        "OBC.PING could not be sent",
        "1 record was not stored",
        "sent by others meanwhile: Ann",
        // The answer to the other one is among the lost packets.
        "2 of 2 commands were not reported",
    ] {
        assert!(has(lossy, remark), "{remark}: {:?}", lossy.remarks);
    }
    assert_eq!(lossy.sent[1].outcome, "It could not be sent");
    assert_eq!(after.remarks, Vec::<String>::new());
}

#[test]
fn procedures_and_runsheets_are_judged_by_their_last_record() {
    let mut tape = Tape::new("runs");
    let queue = |results: &[bool], finished| {
        let mut run = ProcedureRun::new(2, tape.now()).unwrap();
        run.queue.results = results.iter().map(|ok| StepResult { ok: *ok, t: 0.0, note: "n".into() }).collect();
        run.queue.finished = finished;
        Run::new("Ann".into(), Task::Procedure(run))
    };
    let steps = ProcedureRun::new(2, 0.0).unwrap().queue.steps.len();
    let (begun, passed) = (queue(&[], None), queue(&vec![true; steps], Some(true)));
    let first = tape.run(&begun);
    let last = tape.run(&passed);
    // Fewer steps than the mission file has now.
    let mut odd = Run::new(String::new(), Task::Procedure(ProcedureRun::new(2, tape.now()).unwrap()));
    if let Task::Procedure(run) = &mut odd.what {
        run.queue.finished = Some(true);
    }
    tape.run(&odd);
    let sheet = Runsheet::from_text("runsheet: Heat\n# why\nexpect BUS_V > 27 in 1s\nwait 1s\n", 0, "").unwrap();
    let mut whole =
        Run::new("Bo".into(), Task::Sheet(RunsheetRun::new("h.txt".into(), &sheet, &[0, 1, 2], false, 5.0).unwrap()));
    let text = whole.to_text();
    let mut tell = |text: &str| tape.write(RecordKind::Run, text.as_bytes().to_vec());
    let failed = text.replace("line\tyes\t\t\t\texpect", "line\tyes\tfailed\t6\tStill 3\texpect");
    assert_ne!(text, failed);
    tell(&text);
    tell(&failed.replace("running", "failed"));
    let good = text
        .replace("yes\t\t\t\texpect", "yes\tok\t7\t28 V\texpect")
        .replace("yes\t\t\t\twait", "yes\tok\t8\tDone\twait");
    tell(&good.replace("running", "done").replace("state\t5\t", "state\t5\t8"));
    whole.stop(9.0);
    tell(&whole.to_text().replace("state\t5", "state\t6"));
    tell("procedure\tGONE\nby\t\t\nstate\t9\t9\trunning\ntext\tx");
    let report = tape.report(None);
    let results: Vec<_> = report.items.iter().map(|item| (item.result.as_str(), item.by.as_str())).collect();
    assert_eq!(results, [("Passed", "Ann"), ("Not clear", ""), ("Completed", "Bo"), ("Stopped", "Bo")]);
    assert_eq!((report.items[0].number, report.items[0].last), (first, last));
    assert_eq!(report.items[0].requirements, ["PLD-REQ-0002"]);
    assert!(has(&report.items[2], "Line 2 failed at 00:00:06.000 UTC (Still 3)"), "{:?}", report.items[2].remarks);
    // One that cannot be read keeps the whole from being called passed.
    assert_eq!((report.unreadable, report.headline().as_str()), (1, "2 of 5 passed, 3 not concluded"));
    // Any of its records names a run.
    assert_eq!(tape.report(Some(last)).items[0].number, first);
    assert!(read(&tape.path, Some(1)).is_err());
}

#[test]
fn a_requirement_needs_all_its_tests() {
    let mut tape = Tape::new("needs");
    let mut test = |name: &str, about: &str, verdict| {
        tape.begin(name, about);
        tape.step(Some(true), "x", "");
        tape.end(verdict, "");
    };
    test("a", "R-REQ-1: a", Verdict::Failed);
    test("a", "R-REQ-1: a", Verdict::Passed);
    test("b", "R-REQ-2: b", Verdict::Passed);
    test("b", "R-REQ-2: b", Verdict::Failed);
    test("c", "R-REQ-3: c", Verdict::Passed);
    test("d", "Also R-REQ-3", Verdict::Stopped);
    let items = tape.report(None).items;
    let judged = requirements::judge(&items);
    let short: Vec<_> = judged.iter().map(|r| (r.name, r.label(), r.has_history())).collect();
    assert_eq!(
        short,
        [("R-REQ-1", "Verified", true), ("R-REQ-2", "Failed", false), ("R-REQ-3", "Not concluded", false)]
    );
}

#[test]
fn requirements_are_found_in_titles() {
    for (title, found) in [
        ("EPS-REQ-0121: the heater", vec!["EPS-REQ-0121"]),
        ("Checks SYS-REQ-0001, and SYS-REQ-0002.", vec!["SYS-REQ-0001", "SYS-REQ-0002"]),
        ("EPS-1: it works", vec!["EPS-1"]),
        ("Turn the X-57 on: now", vec![]),
        ("SAFE: x", vec![]),
        ("", vec![]),
    ] {
        assert_eq!(requirements::in_title(title), found, "{title}");
    }
}
