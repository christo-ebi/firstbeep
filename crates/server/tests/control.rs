//! One has control and can hand it over, with the real programs.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    reason = "a test may stop at the first surprise"
)]

mod bench;

use std::time::Duration;

use bench::{Bench, Screen, end};
use firstbeep_link::RecordKind;
use firstbeep_link::control::{Control, Wish};
use firstbeep_link::web::{FromScreen, ToScreen, VERSION, Welcome};
use firstbeep_users::{Kept, Role, User, Users};

const FAR: (&str, &str) = ("x-forwarded-for", "100.1.2.3");

/// The cookie that the server gives another device.
fn cookie(bench: &Bench) -> String {
    let (head, body) = bench.get("/sign-in", "X-Forwarded-For: 100.1.2.3\r\n");
    assert_eq!(body, b"open");
    let line = head.lines().find_map(|line| line.strip_prefix("set-cookie: ")).expect("a cookie");
    assert!(line.contains("HttpOnly; SameSite=Strict") && line.contains("Max-Age="), "{line}");
    line.split(';').next().unwrap().into()
}

fn join(bench: &Bench, cookie: &str) -> (Screen, Welcome) {
    let mut screen = bench.connect(&[FAR, ("cookie", cookie), ("user-agent", "Mozilla (iPhone; x)")]).unwrap();
    screen.tell(&FromScreen::Join { version: VERSION, session: String::new(), after: 0 });
    match screen.next() {
        Some(ToScreen::Welcome(welcome)) => (screen, welcome),
        other => panic!("{other:?}"),
    }
}

fn wish(screen: &mut Screen, wish: Wish) {
    screen.tell(&FromScreen::Control { tag: 9, wish });
}

fn control_where(screen: &mut Screen, fits: impl Fn(&Control) -> bool) -> Control {
    loop {
        if let ToScreen::Control(control) = screen.next().expect("still connected")
            && fits(&control)
        {
            return control;
        }
    }
}

fn answer(screen: &mut Screen) -> Result<Vec<u8>, String> {
    loop {
        if let ToScreen::Answer { result, .. } = screen.next().expect("still connected") {
            return result;
        }
    }
}

fn ping(screen: &mut Screen) -> Result<Vec<u8>, String> {
    screen.tell(&FromScreen::Command { tag: 1, at: 0, line: "EPS.PING".into() });
    answer(screen)
}

fn started(name: &str) -> (Bench, Screen, Welcome) {
    let bench = Bench::new(name);
    bench.receive_command();
    let (screen, welcome) = bench.join("", 0);
    (bench, screen, welcome)
}

#[test]
fn control_is_asked_for_handed_over_and_taken_back() {
    let (bench, mut home, me) = started("handover");
    assert!(me.can_command && me.can_take && me.control.holder == me.me);
    let cookie = cookie(&bench);
    let (mut ben, his) = join(&bench, &cookie);
    assert!(!his.can_command && !his.can_take && his.me != 0 && his.control.holder == me.me);
    assert!(ping(&mut ben).unwrap_err().contains("FirstBeep computer has control"));
    // Nobody helps themselves.
    for wanted in [Wish::Take, Wish::Give(his.me), Wish::Give(0), Wish::Refuse(his.me)] {
        wish(&mut ben, wanted);
        assert!(answer(&mut ben).unwrap_err().contains("has control"));
    }

    wish(&mut ben, Wish::CallMe("Ben".into()));
    wish(&mut ben, Wish::Ask);
    let asked = control_where(&mut home, |control| control.find(his.me).is_some_and(|ben| ben.asks));
    assert_eq!((asked.holder, asked.find(his.me).unwrap().name.as_str()), (me.me, "Ben"));
    wish(&mut home, Wish::Refuse(his.me));
    control_where(&mut ben, |control| control.find(his.me).is_some_and(|ben| ben.asks));
    control_where(&mut ben, |control| control.find(his.me).is_some_and(|ben| !ben.asks));
    assert!(ping(&mut ben).is_err());

    wish(&mut home, Wish::Give(his.me));
    control_where(&mut ben, |control| control.holder == his.me);
    let packet = ping(&mut ben).unwrap();
    assert_eq!(bench.receive_command(), packet);
    // The same moment, the other one has lost it, and everything else with it.
    assert!(ping(&mut home).unwrap_err().contains("Ben has control"));
    assert!(bench.request("POST", "/bench", "", b"show \"EPS\" \"BUS_V\"\n").0.contains(" 403 "));
    let his_own = format!("X-Forwarded-For: 100.1.2.3\r\nCookie: {cookie}\r\n");
    assert!(bench.request("POST", "/bench", &his_own, b"show \"EPS\" \"BUS_V\"\n").0.contains(" 204 "));
    let facts = String::from_utf8(bench.get("/recordings.txt", &his_own).1).unwrap();
    assert!(facts.contains("can-change\t1") && facts.contains("can-move\t0"), "{facts}");

    wish(&mut home, Wish::Take);
    control_where(&mut home, |control| control.holder == me.me);
    assert!(ping(&mut ben).is_err());
    assert!(ping(&mut home).is_ok());

    // All of it is in the recording, and who sent the command.
    let records = bench.join("", 0).0.records_until(|r| r.bytes.ends_with(b"from Ben to FirstBeep computer"));
    let given = b"\nControl went from FirstBeep computer to Ben".as_slice();
    let after = records.iter().skip_while(|r| r.bytes != given).collect::<Vec<_>>();
    assert_eq!(after[0].kind, RecordKind::Note);
    assert_eq!((after[1].kind, after[1].bytes.as_slice()), (RecordKind::By, b"Ben".as_slice()));
    assert_eq!((after[2].kind, &after[2].bytes), (RecordKind::Command, &packet));
}

#[test]
fn a_broken_connection_or_a_restart_moves_nothing() {
    let (mut bench, mut home, _) = started("keeps");
    let cookie = cookie(&bench);
    let (mut ben, his) = join(&bench, &cookie);
    wish(&mut ben, Wish::CallMe("Ben".into()));
    control_where(&mut home, |control| control.find(his.me).is_some_and(|ben| ben.name == "Ben"));
    wish(&mut home, Wish::Give(his.me));
    control_where(&mut home, |control| control.holder == his.me);
    drop(ben);
    let gone = control_where(&mut home, |control| control.find(his.me).is_some_and(|ben| !ben.is_there));
    assert_eq!(gone.holder, his.me);
    assert!(ping(&mut home).unwrap_err().contains("Ben has control"));
    // Written on a thread of its own.
    let file = bench.folder.join(format!("control-{}", bench.web_port));
    while !std::fs::read_to_string(&file).unwrap_or_default().contains("Ben") {
        std::thread::sleep(Duration::from_millis(20));
    }
    let secret = cookie.split_once('=').unwrap().1;
    assert!(!std::fs::read_to_string(&file).unwrap().contains(secret));

    end(&mut bench.server);
    bench.start_server();
    let (mut home, me) = bench.join("", 0);
    assert!(!me.can_command && ping(&mut home).unwrap_err().contains("Ben has control"));
    let (mut ben, again) = join(&bench, &cookie);
    assert!(again.can_command && again.me == his.me && ping(&mut ben).is_ok());
    // He can only give it to someone who is there, or back.
    wish(&mut ben, Wish::Give(12345));
    assert!(answer(&mut ben).unwrap_err().contains("still have control"));
    wish(&mut ben, Wish::Give(me.me));
    control_where(&mut home, |control| control.holder == me.me);
    assert!(ping(&mut home).is_ok());
}

#[test]
fn whoever_asks_and_leaves_does_not_ask_any_more() {
    let (bench, mut home, _) = started("leaves");
    let (mut ben, his) = join(&bench, &cookie(&bench));
    wish(&mut ben, Wish::Ask);
    control_where(&mut home, |control| control.find(his.me).is_some_and(|ben| ben.asks && ben.name == "iPhone"));
    drop(ben);
    control_where(&mut home, |control| control.find(his.me).is_none());
    wish(&mut home, Wish::Give(his.me));
    assert!(answer(&mut home).unwrap_err().contains("not connected"));
    assert!(ping(&mut home).is_ok());
}

#[test]
fn others_may_take_it_if_the_server_was_told_so() {
    let (mut bench, _, _) = started("take");
    bench.extra = vec!["--allow-remote-commands".into()];
    end(&mut bench.server);
    bench.start_server();
    bench.join("", 0);
    let (mut ben, his) = join(&bench, &cookie(&bench));
    assert!(!his.can_command && his.can_take);
    wish(&mut ben, Wish::Take);
    control_where(&mut ben, |control| control.holder == his.me);
    assert!(ping(&mut ben).is_ok());
}

#[test]
fn with_users_whoever_commands_first_gets_it() {
    let (bench, _, _) = started("users");
    let file = bench.folder.join("users.kdl");
    for (name, role) in
        [("otto", Role::Operator), ("olga", Role::Operator), ("ada", Role::Admin), ("vera", Role::Viewer)]
    {
        let password = Kept::of("correct horse").unwrap();
        Users::change(&file, |users| users.add(User { name: name.into(), role, password })).unwrap();
    }
    let enter = |name: &str| {
        let (head, _) = bench.request("POST", "/sign-in", "", format!("{name}\ncorrect horse").as_bytes());
        let line = head.lines().find_map(|line| line.strip_prefix("set-cookie: ")).expect("a cookie");
        join(&bench, line.split(';').next().unwrap())
    };
    let (mut otto, his) = enter("otto");
    let (mut olga, hers) = enter("olga");
    let (mut vera, looks) = enter("vera");
    assert!(his.can_command && hers.can_command && his.control.holder == 0);
    assert!(!looks.can_command && looks.me == 0);
    wish(&mut vera, Wish::Take);
    assert!(answer(&mut vera).unwrap_err().contains("viewer"));

    assert!(ping(&mut otto).is_ok());
    let control = control_where(&mut olga, |control| control.holder == his.me);
    assert!(control.people.iter().all(|person| person.name != "vera"));
    assert!(ping(&mut olga).unwrap_err().contains("otto has control"));
    wish(&mut olga, Wish::Take);
    assert!(answer(&mut olga).unwrap_err().contains("Ask for it"));
    // An admin can, and gives it back to whoever commands next.
    let (mut ada, _) = enter("ada");
    wish(&mut ada, Wish::Take);
    control_where(&mut ada, |control| control.holder != his.me && control.holder != 0);
    wish(&mut ada, Wish::Give(0));
    control_where(&mut ada, |control| control.holder == 0);
    assert!(ping(&mut olga).is_ok());
    control_where(&mut ada, |control| control.holder == hers.me);
    // Whoever may not command any more loses it.
    Users::change(&file, |users| users.find_mut("olga").map(|olga| olga.role = Role::Viewer)).unwrap();
    control_where(&mut ada, |control| control.holder == 0);
}
