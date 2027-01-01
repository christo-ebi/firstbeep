//! Commands over the whole way: encoded, sent, carried out and reported.
#![allow(
    clippy::indexing_slicing,
    clippy::unwrap_used,
    clippy::panic,
    reason = "a test may stop at the first surprise"
)]

mod common;

use common::Bench;
use firstbeep_core::format;
use firstbeep_core::ground::{Kind, Outcome, Slot};
use firstbeep_core::language::parse;
use firstbeep_core::mission::demo::{apps, params};
use firstbeep_core::proto::{MessageKind, Stage, Stages, Standard};
use firstbeep_core::wire::{RawPacket, encode_for_link};

/// Whether each stage was reported, and how it went.
fn reported(stages: &Stages<Option<firstbeep_core::ground::StageReport>>) -> [Option<bool>; 4] {
    Stage::ALL.map(|s| stages.get(s).map(|r| r.ok))
}

#[test]
fn the_heater_warms_the_battery() {
    let mut bench = Bench::new();
    let before = bench.latest(params::BAT_TEMP);
    let id = bench.send("EPS.SET_HEATER state=ON");
    bench.run(60);
    assert_eq!(bench.sent(id).outcome, Outcome::Done);
    assert!(bench.latest(params::BAT_TEMP) > before + 4.0);
}

#[test]
fn a_refused_command_gives_the_reason() {
    let mut bench = Bench::new();
    bench.send("OBC.SET_MODE mode=SAFE");
    bench.run(4);
    let id = bench.send("ADC.SET_WHEEL_SPEED speed=100");
    bench.run(4);
    let sent = bench.sent(id);
    assert_eq!((sent.outcome, reported(&sent.stages)), (Outcome::Failed, [Some(true), Some(false), None, None]));
    assert_eq!(sent.summary(), "Not allowed while the computer is in SAFE");
}

#[test]
fn every_standard_tells_what_it_can() {
    for (standard, outcome, summary) in [
        (Standard::Pus, Outcome::Done, "Completed in"),
        (Standard::Cfs, Outcome::Unconfirmed, "Accepted. Completion is not reported"),
        (Standard::FPrime, Outcome::Done, "Completed in"),
    ] {
        let mut bench = Bench::with(standard);
        let good = bench.send("COM.SET_TX_POWER power=20");
        let absent = bench.send("PLD.SELF_TEST");
        bench.run(6);
        assert_eq!(bench.sent(good).outcome, outcome, "{standard:?}");
        assert!(bench.sent(good).summary().starts_with(summary), "{standard:?} {}", bench.sent(good).summary());
        bench.send("OBC.SET_MODE mode=SAFE");
        bench.run(4);
        let refused = bench.send("ADC.SET_WHEEL_SPEED speed=100");
        bench.run(6);
        assert_eq!(bench.sent(refused).outcome, Outcome::Failed, "{standard:?}");
        let reason = match standard {
            Standard::Pus => "Not allowed while the computer is in SAFE",
            Standard::Cfs => "Refused: the app's error counter went up",
            Standard::FPrime => "Failed validation",
        };
        assert!(bench.sent(refused).summary().starts_with(reason), "{}", bench.sent(refused).summary());
        assert_eq!(bench.sent(absent).outcome, Outcome::TimedOut, "{standard:?}");
    }
}

#[test]
fn raw_packets_act_like_what_they_contain() {
    let mut bench = Bench::new();
    let good = RawPacket::from_hex("19 01 C0 33 00 08 2F 08 01 00 01 01 00 FB 08").unwrap();
    let damaged = RawPacket::from_hex("19 01 C0 34 00 08 2F 08 01 00 01 01 00 FB 09").unwrap();
    // Function 99 does not exist. Its checksum is worked out below.
    let mut unknown = good.bytes.clone();
    (unknown[3], unknown[11]) = (0x35, 99);
    let crc = firstbeep_core::proto::checksum::crc16(&unknown[..13]);
    unknown[13..].copy_from_slice(&crc.to_be_bytes());
    let unknown = RawPacket::from_hex(&format::hex(&unknown)).unwrap();
    let ids = [good, damaged, unknown].map(|raw| bench.ground.send_raw(raw, bench.now).unwrap());
    bench.run(14);
    let [good, damaged, unknown] = ids.map(|id| bench.sent(id));
    assert_eq!((good.outcome, damaged.outcome), (Outcome::Done, Outcome::TimedOut));
    assert_eq!((unknown.kind, unknown.summary().as_str()), (Kind::Raw, "Unknown service or function"));
}

#[test]
fn an_effect_is_timed_from_its_command() {
    let mut bench = Bench::new();
    bench.send("OBC.SET_MODE mode=SAFE");
    let effect = bench.ground.effect_on(params::MODE).unwrap();
    assert_eq!((effect.from, effect.after), (1.0, None));
    bench.run(5);
    let after = bench.ground.effect_on(params::MODE).unwrap().after.unwrap();
    assert!((1.0..=4.0).contains(&after), "{after}");
    // Noise alone is not a change, even though a command was just sent.
    assert_eq!(bench.ground.effect_on(params::RAM).unwrap().after, None);
}

#[test]
fn a_command_to_one_subsystem_can_change_another() {
    let mut bench = Bench::new();
    bench.send("COM.SET_TX_POWER power=32");
    bench.run(12);
    let effect = bench.ground.effect_on(params::BUS_I).unwrap();
    assert_eq!((effect.path.as_str(), effect.also.len()), ("COM.SET_TX_POWER", 0));
    assert!(effect.after.is_some());
    // Two commands close together: neither is claimed to be the only cause.
    bench.send("EPS.SET_HEATER state=ON");
    bench.now += 0.2;
    bench.send("OBC.PING");
    bench.run(8);
    let effect = bench.ground.effect_on(params::BUS_I).unwrap();
    assert_eq!((effect.path.as_str(), effect.also.len()), ("OBC.PING", 1));
}

#[test]
fn without_acknowledgement_only_failures_are_reported() {
    let mut bench = Bench::new();
    let id = bench.send("OBC.SET_MODE mode=SAFE ack=none");
    assert_eq!(bench.sent(id).outcome, Outcome::Unconfirmed);
    bench.run(5);
    // It worked, silently.
    assert_eq!(bench.latest(params::MODE), 0.0);
    let sent = bench.sent(id);
    assert_eq!((sent.outcome, reported(&sent.stages)), (Outcome::Unconfirmed, [None; 4]));
    let reports = |bench: &Bench, count: u16| {
        let name = format!("TC {count} ");
        let packets = bench.ground.packets.iter();
        packets.filter(|p| p.kind == MessageKind::CommandReport && p.name.starts_with(&name)).count()
    };
    assert_eq!(reports(&bench, sent.count), 0);
    let id = bench.send("ADC.SET_WHEEL_SPEED speed=100 ack=none");
    bench.run(5);
    let sent = bench.sent(id);
    assert_eq!((sent.outcome, reported(&sent.stages)), (Outcome::Failed, [None, Some(false), None, None]));
    assert_eq!(reports(&bench, sent.count), 1);
    // Nothing is claimed about a subsystem that is not there.
    let id = bench.send("PLD.SELF_TEST ack=none");
    bench.run(20);
    assert_eq!(bench.sent(id).outcome, Outcome::Unconfirmed);
}

#[test]
fn partial_acknowledgement_reports_only_what_was_asked() {
    let mut bench = Bench::new();
    let (accept, complete) = (bench.send("OBC.PING ack=accept"), bench.send("OBC.PING ack=complete"));
    bench.run(5);
    let (accept, complete) = (bench.sent(accept), bench.sent(complete));
    assert_eq!((accept.outcome, reported(&accept.stages)), (Outcome::Unconfirmed, [Some(true), None, None, None]));
    assert_eq!((complete.outcome, reported(&complete.stages)), (Outcome::Done, [None, None, None, Some(true)]));
}

#[test]
fn a_time_tagged_command_runs_on_time_and_not_before() {
    let mut bench = Bench::new();
    let waiting = bench.ground.schedule.waiting().count();
    let due = bench.now + 20.0;
    let id = bench.send("EPS.SET_HEATER state=ON at=+20s");
    bench.run(15);
    assert_eq!((bench.sent(id).outcome, bench.sent(id).app), (Outcome::Done, apps::CORE));
    assert_eq!((bench.ground.schedule.waiting().count(), bench.latest(params::HEATER)), (waiting + 1, 0.0));
    bench.run(10);
    let released = bench.last();
    assert!(matches!(released.kind, Kind::Released(_)));
    assert_eq!((released.t, released.outcome), (due, Outcome::Done));
    assert_eq!((bench.ground.schedule.waiting().count(), bench.latest(params::HEATER)), (waiting, 1.0));
}

#[test]
fn a_silent_time_tagged_command_is_assumed_to_have_run() {
    let mut bench = Bench::new();
    bench.send("EPS.SET_HEATER state=ON ack=none at=+10s");
    bench.run(14);
    assert!(matches!(bench.last().kind, Kind::Released(_)));
    assert_eq!((bench.last().outcome, bench.latest(params::HEATER)), (Outcome::Unconfirmed, 1.0));
}

#[test]
fn scheduled_commands_can_be_deleted_switched_off_or_missed() {
    let mut bench = Bench::new();
    let last = |bench: &Bench| bench.ground.schedule.iter().next_back().unwrap().clone();
    bench.send("THM.PING at=+60s");
    bench.run(4);
    let activity = last(&bench);
    assert_eq!(activity.slot, Slot::Waiting);
    let delete = format!("OBC.DELETE_SCHEDULED apid={}", activity.app().apid);
    let deleted = bench.send(&format!("{delete} seq={}", activity.count));
    let wrong = bench.send(&format!("{delete} seq=9"));
    bench.run(4);
    assert_eq!((bench.sent(deleted).outcome, bench.sent(wrong).outcome), (Outcome::Done, Outcome::Failed));
    assert_eq!(last(&bench).slot, Slot::Deleted);

    bench.send("THM.PING at=+10s");
    bench.send("OBC.DISABLE_SCHEDULE");
    bench.run(15);
    assert!(matches!(last(&bench).slot, Slot::Lost(why) if why.contains("off when")), "{:?}", last(&bench).slot);
    bench.send("OBC.ENABLE_SCHEDULE");
    bench.run(4);

    // Due while the computer restarts.
    bench.send("THM.PING at=+12s");
    bench.run(4);
    bench.send("OBC.REBOOT");
    bench.run(20);
    assert!(matches!(last(&bench).slot, Slot::Lost(why) if why.contains("computer was off")));

    bench.send("OBC.RESET_SCHEDULE");
    bench.run(4);
    assert_eq!((bench.ground.schedule.waiting().count(), bench.latest(params::SCHED_N)), (0, 0.0));
}

#[test]
fn a_bad_release_time_is_stopped_on_the_ground() {
    let mut bench = Bench::new();
    let commands = |bench: &Bench| bench.ground.packets.iter().filter(|p| p.is_command()).count();
    let before = commands(&bench);
    let id = bench.send("OBC.PING at=2020-01-01T00:00:00");
    assert!(bench.sent(id).summary().starts_with("Not sent"));
    assert_eq!((bench.sent(id).kind, commands(&bench)), (Kind::NotSent, before));
}

#[test]
fn a_raw_schedule_packet_is_scheduled() {
    let mut bench = Bench::new();
    let packet = encode_for_link(&parse("OBC.DATA.PING at=+30s").unwrap(), 77, bench.now).unwrap();
    bench.ground.send_raw(RawPacket::from_hex(&format::hex(&packet)).unwrap(), bench.now);
    bench.run(4);
    let activity = bench.ground.schedule.iter().next_back().unwrap();
    assert_eq!((activity.slot, activity.count, activity.app()), (Slot::Waiting, 77, apps::DATA));
}
