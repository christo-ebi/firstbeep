//! What the ground makes of telemetry: values, limits, damage and gaps.
#![allow(
    clippy::indexing_slicing,
    clippy::unwrap_used,
    clippy::panic,
    reason = "a test may stop at the first surprise"
)]

mod common;

use common::{Bench, START};
use firstbeep_core::ground::{Outcome, Packet, direction_label};
use firstbeep_core::mission::demo::{params, subsystems};
use firstbeep_core::mission::messages::report_of;
use firstbeep_core::mission::{App, Health, Param, packets};
use firstbeep_core::proto::checksum::find_damage;
use firstbeep_core::proto::{MessageKind, PrimaryHeader, Severity, Standard};
use firstbeep_core::{limits, wire};
use firstbeep_sim::{Effect, PROBLEMS};

fn count_of(packet: &Packet) -> u16 {
    PrimaryHeader::read(&packet.bytes).unwrap().count
}

#[test]
fn the_history_tells_a_consistent_story() {
    let bench = Bench::new();
    let ground = &bench.ground;
    assert_eq!(ground.history.last_t(), START);
    let outcomes = |o: Outcome| ground.commands.iter().filter(|c| c.outcome == o).count();
    assert_eq!((ground.commands.iter().count(), outcomes(Outcome::Failed), outcomes(Outcome::TimedOut)), (14, 1, 1));
    let warm = ground.events.iter().find(|e| e.text.contains("Battery temperature is outside its warning")).unwrap();
    assert_eq!((warm.param, warm.from_ground), (Some(params::BAT_TEMP), true));
    assert!(ground.events.iter().any(|e| e.text == "Communications telemetry stopped"));
    assert!(ground.events.iter().any(|e| e.text == "Communications telemetry is back"));
    assert!(ground.events.iter().any(|e| e.text == "Battery heater switched on" && !e.from_ground));
    assert_eq!(ground.subsystem_health(subsystems::PLD), Health::Stale);
    // One of them was released on board and never crossed the link.
    assert_eq!(ground.packets.iter().filter(|p| p.is_command()).count(), 13);
    assert_eq!(ground.schedule.waiting().count(), 1);
    assert!(ground.packets.len() <= limits::PACKETS);
    assert!(ground.packets.iter().zip(ground.packets.iter().skip(1)).all(|(a, b)| a.id < b.id));
}

#[test]
fn every_standard_shows_the_same_spacecraft() {
    for standard in Standard::ALL {
        let bench = Bench::with(standard);
        let ground = &bench.ground;
        for param in Param::all().filter(|p| p.app.subsystem != subsystems::PLD) {
            assert!(!bench.latest(param).is_nan(), "{standard:?} {param:?}");
        }
        assert!(ground.packets.iter().all(|p| p.app.is_some()), "{standard:?}: every packet has an app");
        let unknown = |p: &Packet| wire::fields(&p.bytes).iter().any(|f| f.value.contains("unknown"));
        let puzzling = ground.packets.iter().find(|p| !p.is_damaged() && unknown(p));
        assert_eq!(puzzling, None, "{standard:?}: the fields agree with the app");
        let text = "Battery heater switched on";
        let event = ground.events.iter().find(|e| e.text == text).unwrap();
        assert_eq!(event.app.map(|a| a.subsystem), Some(subsystems::EPS));
        let refused = ground.commands.iter().find(|c| c.outcome == Outcome::Failed).unwrap();
        assert_eq!(refused.path(), "ADC.SET_WHEEL_SPEED", "{standard:?}");
        assert!(ground.events.iter().any(|e| e.severity == Severity::High), "{standard:?}");
        assert!(ground.packets.gaps().any(|g| g.count.is_some()), "{standard:?}");
        let damaged = ground.packets.iter().any(|p| p.is_damaged());
        assert_eq!(damaged, packets().capabilities().telemetry_checksum);
    }
}

#[test]
fn damaged_packets_are_kept_but_not_believed() {
    let bench = Bench::new();
    let history = &bench.ground.history;
    let totals = App::all().map(|a| history.packets(a, history.first_t(), 4000)).reduce(|a, b| a.plus(b)).unwrap();
    assert!(totals.damaged > 10 && totals.lost > 10, "{totals:?}");
    let damaged: Vec<&Packet> = bench.ground.packets.iter().filter(|p| p.is_damaged()).collect();
    assert_eq!(damaged.len(), totals.damaged as usize);
    let found = damaged.iter().filter(|p| find_damage(&p.bytes).is_some()).count();
    assert!(found * 2 > damaged.len() && found < damaged.len(), "{found} of {}", damaged.len());
    for packet in damaged {
        let reading = packets().read(&packet.bytes).unwrap();
        let has_values = report_of(&reading.key).unwrap().has_values();
        assert_eq!(!wire::report_values(&packet.bytes, &reading).is_empty(), has_values);
        assert!(bench.ground.packets.good_report_before(packet).is_some_and(|p| packet.t - p.t <= 3.0));
    }
}

#[test]
fn every_flaw_on_a_chart_can_be_opened() {
    let mut bench = Bench::new();
    bench.run(7000);
    let (history, packets) = (&bench.ground.history, &bench.ground.packets);
    for app in App::all() {
        let mut t = history.first_t();
        while t <= history.last_t() {
            let counts = history.packets(app, t, 1);
            assert!(counts.damaged == 0 || packets.damaged_between(&[app], t, t + 1.0).is_some(), "{app:?} {t}");
            assert!(counts.lost == 0 || packets.missing_between(&[app], t, t + 1.0).is_some(), "{app:?} {t}");
            t += 1.0;
        }
    }
    assert!(packets.len() <= limits::PACKETS);
}

#[test]
fn a_missing_packet_lies_between_its_neighbours() {
    let bench = Bench::new();
    let mut single = 0;
    for gap in bench.ground.packets.gaps() {
        let (before, after) = bench.ground.packets.beside(gap);
        if let (Some(before), Some(after), Some(count)) = (before, after, gap.count) {
            let (before, after) = (count_of(before), count_of(after));
            assert!(before < count && count < after, "{before} {count} {after}");
            single += usize::from(after - before == 2);
        }
    }
    assert!(single > 5, "{single}");
    // The radio dropout skipped no counts: nothing was sent.
    assert!(bench.ground.packets.gaps().any(|g| g.count.is_none() && g.until.is_some_and(|u| u - g.t > 30.0)));
}

#[test]
fn every_fault_raises_an_alarm_and_recovers() {
    for problem in PROBLEMS {
        let mut bench = Bench::new();
        assert_ne!(bench.ground.health.of(problem.param), Health::Alarm, "{}", problem.title);
        bench.play(problem.effect());
        bench.run(problem.seconds as u32);
        assert_eq!(bench.ground.health.of(problem.param), Health::Alarm, "{}", problem.title);
        let alarm = bench.ground.events.iter().rev().find(|e| e.param == Some(problem.param)).unwrap();
        assert!(alarm.severity == Severity::High && alarm.t > START, "{}", problem.title);
        bench.run(300);
        assert_eq!(bench.ground.health.of(problem.param), Health::Nominal, "{}", problem.title);
    }
}

#[test]
fn a_frozen_sensor_and_a_silent_subsystem_can_be_told_apart() {
    let mut bench = Bench::new();
    bench.play(Effect::Freeze { param: params::BUS_V, seconds: 20.0 });
    bench.play(Effect::Silence { subsystem: subsystems::THM, seconds: 20.0 });
    bench.run(15);
    let values: Vec<f64> = bench.ground.history.since(params::BUS_V, START + 5.0).to_vec();
    assert!(values.len() > 5 && values.windows(2).all(|pair| pair[0] == pair[1]), "{values:?}");
    assert_eq!(bench.ground.subsystem_health(subsystems::THM), Health::Stale);
    bench.run(30);
    assert_eq!(bench.ground.subsystem_health(subsystems::THM), Health::Nominal);
}

#[test]
fn a_bad_link_damages_packets_until_it_is_over() {
    let mut bench = Bench::new();
    let damaged = |bench: &Bench| bench.ground.packets.iter().filter(|p| p.is_damaged() && p.t > START).count();
    bench.play(Effect::BadLink { lost: 0.0, damaged: 0.5, seconds: 20.0 });
    bench.run(25);
    let during = damaged(&bench);
    assert!(during > 50, "{during}");
    bench.run(30);
    assert!(damaged(&bench) < during + 10);
}

#[test]
fn time_asleep_is_left_empty_and_quickly_passed() {
    let mut bench = Bench::new();
    let before = bench.ground.events.len();
    bench.now += 1800.0;
    bench.ground.poll(bench.now);
    bench.run(10);
    let history = &bench.ground.history;
    assert_eq!(history.last_t(), START + 1810.0);
    let asleep = history.since(params::BUS_V, START + 60.0);
    assert!(asleep.iter().take(1600).all(|v| v.is_nan()));
    assert!(!bench.latest(params::BUS_V).is_nan());
    // Nobody listened, so nothing is reported as lost.
    let stopped = bench.ground.events.iter().skip(before).filter(|e| e.text.contains("stopped")).count();
    assert_eq!(stopped, 0);
}

#[test]
fn packets_are_named_for_people() {
    let bench = Bench::new();
    let mut packets = bench.ground.packets.iter();
    let command = packets.find(|p| p.is_command()).unwrap();
    assert_eq!((direction_label(command.direction), command.name.as_str()), ("TC", "OBC.PING"));
    assert!(packets.any(|p| p.kind == MessageKind::CommandReport && p.name == "TC 41 completed"));
}

#[test]
fn a_worked_out_value_ends_with_what_it_is_made_of() {
    let mut bench = Bench::new();
    bench.run(3);
    let now = |bench: &Bench, param| bench.ground.history.latest(param);
    let power = now(&bench, params::POWER);
    let expected = now(&bench, params::BUS_V) * now(&bench, params::BUS_I);
    assert!((power - expected).abs() < 3.0, "{power} W, and about {expected} W");
    bench.play(Effect::Silence { subsystem: subsystems::EPS, seconds: 30.0 });
    bench.run(12);
    assert!(now(&bench, params::POWER).is_nan());
    assert_eq!(bench.ground.health.of(params::POWER), Health::Stale);
    bench.run(30);
    assert_eq!(bench.ground.health.of(params::POWER), Health::Nominal);
}
