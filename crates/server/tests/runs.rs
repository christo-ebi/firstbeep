//! Queues, runsheets and alerts, which go on without any screen.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    reason = "a test may stop at the first surprise"
)]

mod bench;

use std::thread::sleep;
use std::time::Duration;

use bench::{Bench, MISSION, Screen, end};
use firstbeep_core::mission::messages::{report_key, report_prefix};
use firstbeep_core::mission::{Report, file, install, packets};
use firstbeep_core::proto::TelemetryPacket;
use firstbeep_core::run::{Action, Phase, Raised, Run, Task};
use firstbeep_link::record::{now, seconds};
use firstbeep_link::web::{FromScreen, ToScreen};
use firstbeep_link::{Reader, RecordKind};

fn bench(name: &str) -> (Bench, Screen, String) {
    install(file::load(MISSION).unwrap());
    let bench = Bench::new(name);
    bench.receive_command();
    let (screen, welcome) = bench.join("", 0);
    (bench, screen, welcome.session)
}

fn act(screen: &mut Screen, action: &Action) {
    screen.tell(&FromScreen::Act { tag: 9, at: 0, action: action.to_text() });
}

fn queue(text: &str) -> Action {
    Action::StartQueue { text: text.into(), subsystem: String::new() }
}

fn sheet(text: &str) -> Action {
    let lines = (0..text.lines().count()).collect();
    Action::StartSheet { key: "a.txt".into(), lines, is_single: false, text: text.into() }
}

fn refusal(screen: &mut Screen) -> String {
    loop {
        if let ToScreen::Answer { tag: 9, result } = screen.next().expect("still connected") {
            return result.unwrap_err();
        }
    }
}

/// News about a run that fits.
fn run_where(screen: &mut Screen, fits: impl Fn(&Run) -> bool) -> Run {
    let read = |record: &firstbeep_link::Record| {
        (record.kind == RecordKind::Run).then(|| Run::read(&String::from_utf8_lossy(&record.bytes))).flatten()
    };
    let records = screen.records_until(|record| read(record).is_some_and(|run| fits(&run)));
    records.iter().filter_map(read).find(|run| fits(run)).unwrap()
}

fn phase(run: &Run) -> Option<Phase> {
    if let Task::Sheet(sheet) = &run.what { Some(sheet.phase) } else { None }
}

/// The recorded runs of a session, each as it was last.
fn last_run(bench: &Bench, session: &str) -> Run {
    let reader = Reader::open(&bench.folder.join(session)).unwrap();
    let records = reader.last_ones_of(RecordKind::Run, 10).unwrap();
    Run::read(&String::from_utf8_lossy(&records.last().unwrap().bytes)).unwrap()
}

fn send_voltage(bench: &Bench, volts: f32, count: u16) {
    let key = report_key(Report::all().next().unwrap());
    let data = [report_prefix(0, 0).as_slice(), &volts.to_be_bytes()].concat();
    let packet = TelemetryPacket { key, count, time: seconds(now()), data: &data };
    let packet = packets().encode_telemetry(&packet).unwrap();
    bench.spacecraft.send_to(&packet, ("127.0.0.1", bench.tm_port)).unwrap();
}

#[test]
fn a_queue_goes_on_when_every_screen_is_closed() {
    let (bench, mut screen, session) = bench("queue");
    act(&mut screen, &queue("wait 1s; wait 1s; EPS.PING ack=none"));
    run_where(&mut screen, |run| !run.is_over());
    drop(screen);
    // Nobody looks.
    let command = bench.receive_command();
    assert_eq!(command[..2], [0x19, 0x01]);
    sleep(Duration::from_millis(400));
    let run = last_run(&bench, &session);
    let Task::Queue(queue) = &run.what else { panic!() };
    assert_eq!((queue.finished, queue.results.len()), (Some(true), queue.steps.len()));
    // The recording says what sent it.
    let reader = Reader::open(&bench.folder.join(&session)).unwrap();
    let by = reader.last_of(RecordKind::By, 0).unwrap().unwrap();
    assert!(String::from_utf8(by.bytes).unwrap().starts_with("queue \"wait 1s"));
}

#[test]
fn everyone_can_steer_a_runsheet_and_only_one_thing_runs() {
    let (bench, mut one, session) = bench("sheet");
    let (mut two, _) = bench.join("", 0);
    act(&mut one, &sheet("runsheet: A\nhold Look\nwait 1s\nhold Again\n"));
    run_where(&mut two, |run| phase(run) == Some(Phase::AtHold));
    act(&mut two, &queue("wait 1s"));
    assert!(refusal(&mut two).contains("runsheet \"A\" is running"));
    // Its evidence belongs into one recording.
    let (head, why) = bench.request("POST", "/recordings/start", "", b"");
    assert!(head.contains(" 409 ") && String::from_utf8_lossy(&why).contains("runsheet \"A\""), "{head}");
    act(&mut two, &Action::GoOn { is_single: false });
    let run = run_where(
        &mut one,
        |run| matches!(&run.what, Task::Sheet(sheet) if sheet.phase == Phase::AtHold && sheet.at == 2),
    );
    assert!(run.started() > 0.0);
    act(&mut two, &Action::Stop);
    run_where(&mut one, |run| phase(run) == Some(Phase::Stopped));
    act(&mut two, &Action::Stop);
    assert_eq!(refusal(&mut two), "Nothing is running");
    act(&mut two, &queue("fly away"));
    assert!(!refusal(&mut two).is_empty());
    assert!(last_run(&bench, &session).is_over());
}

#[test]
fn what_was_running_when_the_server_ended_is_shown_as_interrupted() {
    let (mut bench, mut screen, session) = bench("interrupted");
    act(&mut screen, &sheet("runsheet: A\nwait 60s\n"));
    run_where(&mut screen, |run| !run.is_over());
    end(&mut bench.server);
    bench.start_server();
    let (mut screen, _) = bench.join("", 0);
    let run = run_where(&mut screen, Run::is_over);
    assert_eq!(run.note, "The server ended before it did");
    // Nothing goes on by itself, and something new can start.
    act(&mut screen, &queue("wait 0.1s"));
    run_where(&mut screen, |run| matches!(run.what, Task::Queue(_)) && run.is_over());
    assert!(last_run(&bench, &session).note.is_empty());
}

#[test]
fn alerts_are_watched_without_a_screen_and_kept() {
    let (mut bench, mut screen, session) = bench("alerts");
    act(&mut screen, &Action::AddAlert("EPS.BUS_V < 27".into()));
    let told = |screen: &mut Screen| loop {
        if let ToScreen::Alerts(text) = screen.next().expect("still connected")
            && !text.is_empty()
        {
            return text;
        }
    };
    assert!(told(&mut screen).ends_with("EPS.BUS_V < 27\n"));
    drop(screen);
    let file = bench.folder.join("alerts.txt");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "EPS.BUS_V < 27\n");
    end(&mut bench.server);
    bench.start_server();
    for count in 0..3 {
        send_voltage(&bench, 26.5, count);
        sleep(Duration::from_millis(900));
    }
    let reader = Reader::open(&bench.folder.join(&session)).unwrap();
    let raised = reader.last_ones_of(RecordKind::Run, 10).unwrap();
    let raised: Vec<Raised> = raised.iter().filter_map(|r| Raised::read(&String::from_utf8_lossy(&r.bytes))).collect();
    assert_eq!(raised.iter().map(|raised| raised.value).collect::<Vec<_>>(), [26.5], "once, not with every sample");
    let (mut screen, _) = bench.join("", 0);
    assert!(told(&mut screen).starts_with("1\t"), "it is active");
    act(&mut screen, &Action::RemoveAlert("EPS.BUS_V < 27".into()));
    sleep(Duration::from_millis(300));
    assert!(!file.exists());
}

#[test]
fn a_silent_spacecraft_is_told_to_start_again() {
    let (bench, mut screen, _) = bench("silent");
    bench.spacecraft.set_read_timeout(Some(Duration::from_secs(9))).unwrap();
    assert_eq!(bench.receive_command(), [0x18, 0x80, 0xC0, 0, 0, 1, 2, 3]);
    // Not while something arrives.
    for count in 0..9 {
        send_voltage(&bench, 28.0, count);
        sleep(Duration::from_millis(1_000));
    }
    let commands = screen.records_until(|record| record.kind == RecordKind::Telemetry);
    let after = commands.iter().filter(|record| record.kind == RecordKind::Command).count();
    bench.spacecraft.set_read_timeout(Some(Duration::from_millis(100))).unwrap();
    assert!(bench.spacecraft.recv(&mut [0; 100]).is_err() && after <= 2);
}
