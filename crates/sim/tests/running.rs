//! Queues, runsheets and test procedures against the simulated spacecraft.
#![allow(
    clippy::indexing_slicing,
    clippy::unwrap_used,
    clippy::panic,
    reason = "a test may stop at the first surprise"
)]

mod common;

use common::{Bench, START};
use firstbeep_core::ground::Kind;
use firstbeep_core::language::{Entry, Runsheet, examples, read_entry};
use firstbeep_core::run::{Phase, ProcedureRun, QueueRun, RunsheetRun, procedures};

fn queue(text: &str, seconds: u32) -> (QueueRun, Bench) {
    let Ok(Entry::Queue(steps)) = read_entry(text, None) else { panic!("{text}") };
    let mut bench = Bench::new();
    let mut run = QueueRun::new(text.into(), steps, bench.now);
    bench.run_with(seconds, |ground, now| {
        run.poll(ground, now);
    });
    (run, bench)
}

#[test]
fn a_true_check_passes_and_a_false_one_fails() {
    assert_eq!(queue("EPS.SET_HEATER state=ON expect BAT_TEMP > 25 in 60s", 90).0.finished, Some(true));
    let (run, _) = queue("EPS.SET_HEATER state=OFF expect BAT_TEMP > 30 in 5s", 30);
    assert_eq!(run.finished, Some(false));
    assert!(run.results.last().unwrap().note.starts_with("Still"));
}

#[test]
fn nothing_is_sent_after_a_failure() {
    let (run, bench) = queue("PLD.SELF_TEST; EPS.SET_PAYLOAD_RAIL state=ON", 40);
    assert_eq!((run.finished, bench.count("PAYLOAD_RAIL")), (Some(false), 0));
}

#[test]
fn silent_and_scheduled_commands_fit_in_a_queue() {
    let text = "OBC.PING ack=none; EPS.SET_HEATER state=ON at=+15s; expect EPS.HEATER = ON in 30s";
    let (run, bench) = queue(text, 60);
    assert_eq!(run.finished, Some(true), "{:?}", run.results);
    assert!(bench.ground.commands.iter().any(|c| matches!(c.kind, Kind::Released(_)) && c.text.contains("HEATER")));
    let (run, _) = queue("OBC.PING at=2020-01-01T00:00:00; EPS.SET_HEATER state=ON", 10);
    assert_eq!((run.finished, run.results.len()), (Some(false), 1));
}

#[test]
fn waits_are_kept_between_commands() {
    let (run, bench) = queue("OBC.PING; wait 20s; OBC.PING", 40);
    assert_eq!(run.finished, Some(true));
    let times: Vec<f64> = bench.ground.commands.iter().rev().take(2).map(|c| c.t).collect();
    assert!(times[0] - times[1] >= 20.0);
}

#[test]
fn procedures_pass_and_a_missing_camera_fails() {
    for (i, passes) in [true, true, false].into_iter().enumerate() {
        let mut bench = Bench::new();
        let mut run = ProcedureRun::new(i, bench.now).unwrap();
        bench.run_with(200, |ground, now| {
            run.queue.poll(ground, now);
        });
        assert_eq!(run.queue.finished, Some(passes), "{} {:?}", procedures()[i].id, run.queue.results);
        if !passes {
            assert!(run.queue.results[1].note.contains("No answer"));
        }
    }
}

fn sheet(lines: &[&str]) -> Runsheet {
    Runsheet { id: 9, name: "T".into(), lines: lines.iter().map(|l| l.to_string()).collect(), watch: vec![] }
}

fn start(sheet: &Runsheet, is_single: bool) -> RunsheetRun {
    let all: Vec<usize> = (0..sheet.lines.len()).collect();
    RunsheetRun::new("t".into(), sheet, &all, is_single, START).unwrap()
}

fn go(bench: &mut Bench, run: &mut RunsheetRun, seconds: u32) {
    bench.run_with(seconds, |ground, now| {
        run.poll(ground, now);
    });
}

#[test]
fn the_examples_run_to_the_end() {
    for sheet in examples() {
        let (mut bench, mut run) = (Bench::new(), start(&sheet, false));
        for _ in 0..3 {
            go(&mut bench, &mut run, 60);
            if run.phase == Phase::AtHold {
                run.resume(false, bench.now);
            }
        }
        assert!(run.is_clean(), "{}", run.report());
    }
}

#[test]
fn a_failure_stops_everything_until_someone_decides() {
    let mut bench = Bench::new();
    let mut run = start(&sheet(&["PLD.SELF_TEST", "EPS.SET_PAYLOAD_RAIL state=ON"]), false);
    go(&mut bench, &mut run, 30);
    assert_eq!((run.phase, run.at, bench.count("PAYLOAD_RAIL")), (Phase::Failed, 0, 0));
    run.resume(false, bench.now);
    go(&mut bench, &mut run, 20);
    assert_eq!(run.phase, Phase::Failed);
    run.skip(bench.now);
    go(&mut bench, &mut run, 5);
    assert_eq!((run.phase, bench.count("PAYLOAD_RAIL")), (Phase::Paused, 0));
    run.resume(false, bench.now);
    go(&mut bench, &mut run, 5);
    assert_eq!((run.phase, bench.count("PAYLOAD_RAIL"), run.is_clean()), (Phase::Done, 1, false));
    assert!(run.report().contains("SKIPPED"));
}

#[test]
fn stepping_runs_one_line_per_press() {
    let mut bench = Bench::new();
    let mut run = start(&sheet(&["OBC.PING", "# note", "THM.PING", "OBC.PING"]), true);
    let before = bench.count("PING");
    for done in 1..=3 {
        go(&mut bench, &mut run, 6);
        assert_eq!(bench.count("PING"), before + done);
        run.resume(true, bench.now);
    }
    assert_eq!(run.phase, Phase::Done);
}

#[test]
fn hold_points_wait_and_warn_about_what_follows() {
    let mut bench = Bench::new();
    let mut run = start(&sheet(&["hold check the harness", "EPS.SET_PAYLOAD_RAIL state=ON", "OBC.PING"]), false);
    go(&mut bench, &mut run, 30);
    assert_eq!((run.phase, run.status().as_str()), (Phase::AtHold, "Hold: check the harness"));
    assert!(run.is_critical_ahead(true));
    run.resume(true, bench.now);
    go(&mut bench, &mut run, 6);
    assert_eq!((run.phase, run.at), (Phase::Paused, 2));
    assert!(!run.is_critical_ahead(false));
    run.stop(bench.now);
    go(&mut bench, &mut run, 6);
    assert_eq!(run.phase, Phase::Stopped);
}

#[test]
fn only_the_chosen_lines_run() {
    let sheet = sheet(&["OBC.PING", "nonsense", "THM.PING", "EPS.SET_PAYLOAD_RAIL state=ON", "OBC.PING"]);
    let mut bench = Bench::new();
    let before = bench.count("PING");
    let mut run = RunsheetRun::new("t".into(), &sheet, &[2], false, START).unwrap();
    assert!(!run.is_critical_ahead(false));
    go(&mut bench, &mut run, 8);
    assert_eq!((run.phase, bench.count("PING"), run.is_clean()), (Phase::Done, before + 1, true));
    assert_eq!((bench.last().text.as_str(), run.status().as_str()), ("THM.PING", "Line 3 completed"));
    assert_eq!(run.report().matches("NOT CHOSEN").count(), 4);
    let mut two = RunsheetRun::new("t".into(), &sheet, &[4, 0], false, bench.now).unwrap();
    go(&mut bench, &mut two, 12);
    assert_eq!((two.phase, bench.count("PING")), (Phase::Done, before + 3));
    assert!(RunsheetRun::new("t".into(), &sheet, &[1], false, START).unwrap_err().starts_with("Line 2"));
    assert!(RunsheetRun::new("t".into(), &sheet, &[], false, START).is_err());
    assert!(RunsheetRun::new("t".into(), &sheet, &[3], false, START).unwrap().is_critical_ahead(true));
}

#[test]
fn watch_lines_record_the_new_value() {
    let mut bench = Bench::new();
    let mut run = start(&sheet(&["OBC.SET_MODE mode=SAFE", "watch OBC.MODE, PLD.SENS_T"]), false);
    go(&mut bench, &mut run, 8);
    let note = &run.result(1).unwrap().note;
    assert_eq!(note, "Software mode SAFE, was NOMINAL; Sensor temperature no data");
}

#[test]
fn a_value_from_before_the_check_does_not_count() {
    // The voltage was right before the check began, and nothing arrives after.
    let mut bench = Bench::new();
    bench.run_with(1, |_, _| {});
    let params = firstbeep_core::mission::demo::params::BUS_V;
    let before = bench.ground.history.latest(params);
    assert!(before > 20.0);
    let Ok(Entry::Queue(steps)) = read_entry("expect BUS_V > 20 in 1s", None) else { panic!("a queue") };
    let mut run = QueueRun::new("check".into(), steps, bench.now + 1.0);
    run.poll(&mut bench.ground, bench.now + 3.0);
    assert_eq!((run.finished, run.results[0].note.as_str()), (Some(false), "No value arrived in 1 s"));
}
