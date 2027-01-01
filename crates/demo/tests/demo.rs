//! The pretend server, as the app and its visitors use it.
#![allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::panic,
    reason = "a test may stop at the first surprise"
)]

use firstbeep_core::ground::{Event, EventKind, Ground};
use firstbeep_core::language::parse;
use firstbeep_core::mission::{Param, file, mission, use_standard};
use firstbeep_core::proto::packet::split;
use firstbeep_core::proto::{Severity, Standard};
use firstbeep_core::run::{Action, TestLine, Verdict};
use firstbeep_core::source::{Crossing, DataSource, Received};
use firstbeep_demo::scenarios::{self, Step};
use firstbeep_demo::{Reply, Server};
use firstbeep_link::control::Wish;
use firstbeep_link::record::seconds;
use firstbeep_link::web::{FromScreen, State, ToScreen, VERSION, Welcome};
use firstbeep_link::{Record, RecordKind};

const NOW: f64 = 1_798_621_200.0;
const TESTS: &str = "script\theater.star\t\t\n\
    test\ttest_current\tEPS-REQ-0121: the heater draws current\n\
    step\t0\t6\ttm\tRead EPS.BUS_I\tkept as before\n\
    step\t0\t7\tsend\tSend EPS.SET_HEATER state=ON\t\n\
    step\t0\t8\texpect\tExpect EPS.HEATER equal to ON\t\n\
    step\t0\t9\texpect\tExpect EPS.BUS_I above before + 0.2\twithin 20 s\n\
    line\t4\tdef test_current():\n\
    test\ttest_wrong\tThe bus carries 90 V\n\
    step\t0\t12\texpect\tExpect EPS.BUS_V above 90\twithin 3 s\n\
    after\n\
    step\t0\t19\tif\tIf EPS.HEATER is ON\t\n\
    step\t1\t20\tsend\tSend EPS.SET_HEATER state=OFF\t\n";

/// A screen that is connected.
struct Visit {
    server: Server,
    now: f64,
    welcome: Welcome,
    inbox: Vec<ToScreen>,
}

impl Visit {
    fn new() -> Visit {
        Visit::with(Server::new(NOW, "", TESTS.into()))
    }

    fn with(mut server: Server) -> Visit {
        let join = FromScreen::Join { version: VERSION, session: String::new(), after: 0 };
        server.take(1, &join.to_bytes(), NOW);
        let mut inbox = read(&mut server);
        let ToScreen::Welcome(welcome) = inbox.remove(0) else { panic!("no welcome") };
        Visit { server, now: NOW, welcome, inbox }
    }

    fn tell(&mut self, message: &FromScreen) {
        self.server.take(1, &message.to_bytes(), self.now);
        self.inbox.extend(read(&mut self.server));
    }

    /// Lets time pass, and returns what was said meanwhile and before.
    fn run(&mut self, seconds: u32) -> Vec<ToScreen> {
        for _ in 0..seconds * 10 {
            self.now += 0.1;
            self.server.tick(self.now);
            self.inbox.extend(read(&mut self.server));
        }
        std::mem::take(&mut self.inbox)
    }

    fn command(&mut self, line: &str) {
        self.tell(&FromScreen::Command { tag: 5, at: 0, line: line.into() });
    }
}

fn read(server: &mut Server) -> Vec<ToScreen> {
    server.take_outbox().iter().map(|post| ToScreen::read(&post.bytes).unwrap()).collect()
}

fn records(said: &[ToScreen]) -> Vec<&Record> {
    said.iter()
        .filter_map(|m| if let ToScreen::Records(records) = m { Some(records) } else { None })
        .flatten()
        .collect()
}

fn states(said: &[ToScreen]) -> Vec<State> {
    said.iter().filter_map(|m| if let ToScreen::State(state) = m { Some(*state) } else { None }).collect()
}

fn by(said: &[ToScreen]) -> Vec<String> {
    let signed = records(said).into_iter().filter(|r| r.kind == RecordKind::By);
    signed.map(|r| String::from_utf8_lossy(&r.bytes).into_owned()).collect()
}

/// A ground session of what was recorded.
fn ground(said: &[ToScreen]) -> Ground {
    struct Played(Vec<Received>);
    impl DataSource for Played {
        fn send(&mut self, _packet: &[u8], _now: f64) {}
        fn receive(&mut self, now: f64) -> Vec<Received> {
            let count = self.0.iter().take_while(|r| r.t <= now).count();
            self.0.drain(..count).collect()
        }
    }
    let received = records(said).into_iter().filter(|r| r.kind == RecordKind::Telemetry).flat_map(|record| {
        let t = seconds(record.t);
        split(&record.bytes).map(move |p| Received { t, what: Crossing::Telemetry, bytes: p.to_vec() })
    });
    let received: Vec<Received> = received.collect();
    let (begin, end) = (received.first().unwrap().t, received.last().unwrap().t);
    let mut ground = Ground::new(Box::new(Played(received)), begin.floor() - 1.0);
    (0..=(end - begin) as u32 + 1).for_each(|second| ground.poll(begin + f64::from(second)));
    ground
}

#[test]
fn a_screen_gets_an_hour_of_history_and_then_what_is_live() {
    for standard in Standard::ALL {
        use_standard(standard);
        let mut visit = Visit::new();
        let welcome = visit.welcome.clone();
        assert_eq!(file::load(&welcome.mission).unwrap().standard, standard);
        assert!(welcome.can_command && welcome.pushed_after > 20_000, "{standard:?} {}", welcome.pushed_after);
        // Older ones are asked for, and nothing is left out.
        let mut next = 0;
        while next < welcome.pushed_after {
            visit.tell(&FromScreen::More { after: next, until: welcome.pushed_after, count: 4_000 });
            let Some(ToScreen::Older(older)) = visit.inbox.pop() else { panic!("no answer") };
            assert_eq!(older[0].id, next + 1);
            next = older.last().unwrap().id;
        }
        let said = visit.run(5);
        let ids: Vec<u64> = records(&said).iter().map(|r| r.id).collect();
        assert!(ids[0] == welcome.pushed_after + 1 && ids.windows(2).all(|pair| pair[1] == pair[0] + 1));
    }
}

#[test]
fn every_scenario_can_be_read_and_played_to_its_end() {
    let pages =
        ["/commands", "/packets", "/traffic", "/events", "/compare", "/telemetry", "/recordings", "/interfaces"];
    let mut ids: Vec<&str> = scenarios::all().map(|s| s.id).collect();
    assert!(ids.len() >= 25);
    for scenario in scenarios::all() {
        let name = scenario.title;
        assert!(scenario.about.len() < 130 && scenario.look.len() >= 2, "{name}");
        for look in scenario.look {
            let (path, query) = look.page.split_once("?p=").unwrap_or((look.page, ""));
            assert!(path == "/" || path.starts_with("/subsystem/") || pages.contains(&path), "{name}: {path}");
            let subsystem =
                path.strip_prefix("/subsystem/").map(|subsystem| format!("{subsystem}.")).unwrap_or_default();
            for param in query.split(',').filter(|param| !param.is_empty()) {
                let param = format!("{subsystem}{param}");
                assert!(Param::all().any(|p| p.path() == param), "{name}: {param}");
            }
        }
        assert!(scenario.steps.windows(2).all(|pair| pair[0].0 <= pair[1].0), "{name}: steps in their order");
        for (at, step) in scenario.steps {
            assert!(*at < scenario.seconds, "{name}");
            if let Step::Send(line) = step {
                assert!(parse(line).is_ok(), "{name}: {line}");
            }
        }
        let mut visit = Visit::new();
        assert!(visit.server.play(scenario.id));
        visit.run(1);
        assert_eq!(visit.server.playing().unwrap().0, scenario.id);
        visit.run(scenario.seconds as u32 + 1);
        assert!(visit.server.playing().is_none(), "{name}");
    }
    ids.sort_unstable();
    assert!(ids.windows(2).all(|pair| pair[0] != pair[1]), "each has a name of its own");
}

/// What goes wrong on board has to show, and ordinary moments must not alarm.
#[test]
fn trouble_raises_alarms_and_ordinary_moments_do_not() {
    let alarms = |id: &str| {
        let scenario = scenarios::find(id).unwrap();
        let mut visit = Visit::new();
        // What is left from the hour before goes away.
        visit.run(200);
        visit.server.play(id);
        let ground = ground(&visit.run(scenario.seconds as u32));
        // A subsystem that restarts on purpose is silent for a while, which is said as well.
        let is_alarm =
            |e: &&Event| EventKind::of(e).from_ground && e.severity == Severity::High && !e.text.contains("stopped");
        let mut all: Vec<&str> = ground.events.iter().filter(is_alarm).filter_map(|e| Some(e.param?.id)).collect();
        all.sort_unstable();
        all.dedup();
        all
    };
    for scenario in scenarios::GROUPS[0].scenarios {
        assert_eq!(alarms(scenario.id), Vec::<&str>::new(), "{}", scenario.title);
    }
    for (id, expected) in [
        ("low-voltage", "BUS_V"),
        ("hot-computer", "OBC_T"),
        ("battery-drain", "BAT_SOC"),
        ("heater-stuck", "BAT_TEMP"),
        ("tumbling", "RATE_X"),
        ("fast-wheel", "WHEEL"),
        ("busy-processor", "CPU"),
        ("weak-signal", "RSSI"),
    ] {
        assert!(alarms(id).contains(&expected), "{id}: {:?}", alarms(id));
    }
}

#[test]
fn trouble_on_the_ground_is_told_and_passes() {
    let mut visit = Visit::new();
    visit.server.play("full-disk");
    let said = visit.run(10);
    assert!(states(&said).last().is_some_and(|s| s.has_recorder && !s.is_recording));
    visit.server.play("no-recorder");
    let said = visit.run(5);
    assert!(states(&said).last().is_some_and(|s| !s.has_recorder));
    visit.command("EPS.PING");
    assert!(visit.run(1).iter().any(|m| matches!(m, ToScreen::Answer { tag: 5, result: Err(_) })));
    assert!(states(&visit.run(30)).last().is_some_and(|s| s.has_recorder && s.is_recording));

    visit.server.play("slow-network");
    (0..20).for_each(|_| visit.server.tick(visit.now));
    visit.now += 2.0;
    visit.server.tick(visit.now);
    assert!(visit.server.take_outbox().iter().all(|post| post.delay == 2.0));

    visit.server.play("no-connection");
    visit.run(2);
    assert!(!visit.server.is_reachable());
    visit.run(20);
    assert!(visit.server.is_reachable());
}

#[test]
fn ben_gets_control_uses_it_and_gives_it_back() {
    let mut visit = Visit::new();
    visit.server.play("colleague");
    let said = visit.run(2);
    let ben = said.iter().rev().find_map(|m| match m {
        ToScreen::Control(control) => control.people.iter().find(|p| p.asks).cloned(),
        _ => None,
    });
    visit.tell(&FromScreen::Control { tag: 1, wish: Wish::Give(ben.unwrap().id) });
    visit.command("EPS.PING");
    let said = visit.run(15);
    assert!(said.iter().any(|m| matches!(m, ToScreen::Answer { tag: 5, result: Err(why) } if why.contains("Ben"))));
    assert_eq!(by(&said).iter().filter(|name| *name == "Ben").count(), 3);
    let said = visit.run(10);
    assert!(said.iter().any(|m| matches!(m, ToScreen::Control(control) if control.holder == visit.welcome.me)));
    visit.command("EPS.PING");
    assert!(visit.run(1).iter().any(|m| matches!(m, ToScreen::Answer { tag: 5, result: Ok(_) })));
}

#[test]
fn tests_pass_and_fail_and_tidy_up() {
    let mut visit = Visit::new();
    visit.run(200);
    let mut result = |test: &str| {
        visit.tell(&FromScreen::RunTest { tag: 2, at: 0, file: "heater.star".into(), test: test.into() });
        let said = visit.run(60);
        let lines: Vec<TestLine> = records(&said)
            .into_iter()
            .filter(|r| r.kind == RecordKind::Test)
            .filter_map(|r| TestLine::read(&r.bytes))
            .collect();
        let Some(TestLine::Ended { verdict, note }) = lines.last().cloned() else { panic!("{lines:?}") };
        (verdict, note, lines.len())
    };
    // Begin, four steps, one to tidy up, and the end.
    assert_eq!(result("test_current"), (Verdict::Passed, String::new(), 7));
    let (verdict, note, _) = result("test_wrong");
    assert!(verdict == Verdict::Failed && note.starts_with("Line 12: Expect EPS.BUS_V above 90. It was 28"), "{note}");
}

#[test]
fn a_queue_runs_and_an_alert_is_kept() {
    let mut visit = Visit::new();
    let queue = Action::StartQueue { text: "EPS.PING; wait 1s; OBC.PING".into(), subsystem: String::new() };
    visit.tell(&FromScreen::Act { tag: 3, at: 0, action: queue.to_text() });
    let said = visit.run(15);
    let sent = records(&said).iter().filter(|r| r.kind == RecordKind::Command).count();
    assert!(sent == 2 && by(&said).iter().all(|name| name.contains("queue")), "{:?}", by(&said));
    visit.tell(&FromScreen::Act { tag: 3, at: 0, action: Action::AddAlert("BUS_V < 27".into()).to_text() });
    let files = visit.server.take_files().unwrap();
    let mut next = Visit::with(Server::new(NOW, &files, String::new()));
    assert!(next.run(1).iter().any(|m| matches!(m, ToScreen::Alerts(text) if text.contains("BUS_V < 27"))));
}

#[test]
fn files_are_kept_and_nobody_writes_over_another() {
    let mut server = Server::new(NOW, "", String::new());
    let ask = |server: &mut Server, method: &str, path: &str, body: &str| server.request(method, path, body);
    let Reply { text, .. } = ask(&mut server, "GET", "/runsheets.txt", "");
    assert_eq!(text.split('\u{1e}').count(), 3);
    assert_eq!(ask(&mut server, "POST", "/runsheets/mine.txt", "\u{1e}wait 1s\n").status, 204);
    assert_eq!(ask(&mut server, "POST", "/runsheets/mine.txt", "other\u{1e}wait 2s\n").status, 409);
    assert_eq!(ask(&mut server, "POST", "/runsheets/new.txt?was=mine.txt", "wait 1s\n\u{1e}wait 3s\n").status, 204);
    let files = server.take_files().unwrap();
    let mut next = Server::new(NOW, &files, String::new());
    let Reply { text, .. } = ask(&mut next, "GET", "/runsheets.txt", "");
    assert!(text.contains("new.txt\nwait 3s") && !text.contains("mine.txt"));
    // All deleted, they do not come back.
    for sheet in text.split('\u{1e}') {
        let (name, body) = sheet.split_once('\n').unwrap();
        assert_eq!(ask(&mut next, "DELETE", &format!("/runsheets/{name}"), body).status, 204, "{name}");
    }
    let mut last = Server::new(NOW, &next.take_files().unwrap(), String::new());
    assert!(ask(&mut last, "GET", "/runsheets.txt", "").text.is_empty());
    assert_eq!(ask(&mut last, "POST", "/recordings/stop", "").status, 204);
    assert!(ask(&mut last, "GET", "/recordings.txt", "").text.contains("state\tstopped"));
    assert!(mission().name == "Pip-1");
}
