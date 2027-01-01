//! Screens far away, on a slow connection.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    reason = "a test may stop at the first surprise"
)]

mod bench;

use std::time::{Duration, Instant};

use bench::{Bench, Screen, are_consecutive, is};
use firstbeep_core::run::Action;
use firstbeep_link::record::now;
use firstbeep_link::web::{FromScreen, ToScreen};

/// Sends telemetry at a pace that nothing gets lost.
fn send(bench: &Bench, numbers: std::ops::RangeInclusive<u32>) {
    for number in numbers {
        bench.send_telemetry(number);
        if number % 50 == 0 {
            std::thread::sleep(Duration::from_millis(5));
        }
    }
}

/// Everything that comes within a time.
fn within(screen: &mut Screen, time: Duration) -> Vec<ToScreen> {
    let until = Instant::now() + time;
    std::iter::from_fn(|| (Instant::now() < until).then(|| screen.next_within(until - Instant::now())).flatten())
        .collect()
}

#[test]
fn what_is_live_comes_first_and_what_is_older_when_asked_for() {
    let bench = Bench::new("live-first");
    let (mut first, _) = bench.join("", 0);
    send(&bench, 1..=2_600);
    first.records_until(is(2_600));

    let (mut screen, welcome) = bench.join("", 0);
    assert!(welcome.shown_after < welcome.pushed_after && welcome.last - welcome.pushed_after <= 2_000, "{welcome:?}");
    send(&bench, 2_601..=2_601);
    let live = screen.records_until(is(2_601));
    assert!(are_consecutive(&live));
    assert_eq!(live[0].id, welcome.pushed_after + 1);
    let mut older = vec![];
    let mut after = welcome.shown_after;
    while let Some(part) = screen.more(after, welcome.pushed_after, 250) {
        after = part.last().unwrap().id;
        older.extend(part);
    }
    older.extend(live);
    assert!(are_consecutive(&older) && older[0].id == welcome.shown_after + 1);

    // A screen that has nearly everything gets the rest at once.
    let (_, again) = bench.join(&welcome.session, welcome.last - 5);
    assert_eq!((again.shown_after, again.pushed_after), (welcome.last - 5, welcome.last - 5));
}

#[test]
fn a_command_that_was_long_on_its_way_is_not_sent() {
    let bench = Bench::new("late-command");
    let (mut screen, _) = bench.join("", 0);
    let mut command = |seconds_ago: i64| {
        let at = now() - seconds_ago * 1_000_000_000;
        screen.tell(&FromScreen::Command { tag: 3, at, line: "EPS.PING".into() });
        loop {
            if let ToScreen::Answer { tag: 3, result } = screen.next().unwrap() {
                break result;
            }
        }
    };
    assert!(command(1).is_ok());
    assert!(command(8).unwrap_err().contains("The network is slow"));
    // To stop is never too late. Nothing is running, which is another answer.
    screen.tell(&FromScreen::Act { tag: 4, at: 1, action: Action::Stop.to_text() });
    screen.tell(&FromScreen::Act { tag: 5, at: 1, action: Action::Skip.to_text() });
    let late = loop {
        if let ToScreen::Answer { tag, result: Err(why) } = screen.next().unwrap()
            && why.contains("too long")
        {
            break tag;
        }
    };
    assert_eq!(late, 5);
}

#[test]
fn a_slow_connection_gets_what_has_waited_and_no_more_than_it_can_carry() {
    let bench = Bench::new("slow");
    let (mut screen, _) = bench.join("", 0);
    // Tells that nothing has arrived, and then no more.
    screen.tell(&FromScreen::Ping { stamp: 1, taken: 0 });
    within(&mut screen, Duration::from_secs(5));
    send(&bench, 1..=40);
    let held = within(&mut screen, Duration::from_millis(1_500));
    assert!(held.is_empty(), "{held:?}");
    // It is still answered at once.
    screen.tell(&FromScreen::Ping { stamp: 2, taken: 0 });
    let answer = screen.next();
    assert!(matches!(answer, Some(ToScreen::Pong { stamp: 2, .. })), "{answer:?}");
    // All has arrived, so the rest comes, and nothing is missing.
    screen.tell(&FromScreen::Ping { stamp: 3, taken: u64::MAX });
    screen.next();
    let records = screen.records_until(is(40));
    assert!(records.len() == 40 && are_consecutive(&records));

    // After a long time, it goes on with what is live, and says so.
    screen.tell(&FromScreen::Ping { stamp: 4, taken: 0 });
    within(&mut screen, Duration::from_secs(5));
    send(&bench, 41..=60);
    within(&mut screen, Duration::from_secs(21));
    screen.tell(&FromScreen::Ping { stamp: 5, taken: u64::MAX });
    let skipped = loop {
        if let ToScreen::Skipped(after) = screen.next().unwrap() {
            break after;
        }
    };
    send(&bench, 61..=61);
    let mut live = screen.records_until(is(61));
    assert_eq!(live[0].id, skipped + 1);
    // What was left out is still there, also what the server did meanwhile.
    let mut all = screen.more(records.last().unwrap().id, skipped, 1_000).unwrap();
    all.append(&mut live);
    assert!(are_consecutive(&all) && all[0].id == records.last().unwrap().id + 1);
    assert!((41..=61).all(|number| all.iter().any(is(number))));
}
