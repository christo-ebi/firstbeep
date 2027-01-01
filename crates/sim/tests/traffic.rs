//! What the traffic counters say about the simulated spacecraft.

#![allow(
    clippy::indexing_slicing,
    clippy::unwrap_used,
    clippy::panic,
    reason = "a test may stop at the first surprise"
)]

mod common;

use common::Bench;
use firstbeep_core::mission::messages::{report_key, report_length};
use firstbeep_core::mission::{Report, demo::reports};
use firstbeep_core::proto::{Direction, Part, Standard};
use firstbeep_core::traffic::{
    DownlinkPlan, Group, MessageTraffic, Route, Stream, TrafficView, Usage, Window, findings,
};

const TM: Direction = Direction::Telemetry;

fn message(bench: &Bench, report: Report) -> MessageTraffic {
    bench.ground.traffic.get(Stream::Message(report_key(report))).unwrap().clone()
}

#[test]
fn every_byte_on_the_link_is_counted_once() {
    for standard in Standard::ALL {
        let mut bench = Bench::with(standard);
        let counted = |bench: &Bench| bench.ground.traffic.messages().map(|m| m.bytes).sum::<u64>();
        let newest = |bench: &Bench| bench.ground.packets.iter().next_back().unwrap().id;
        let (before, last) = (counted(&bench), newest(&bench));
        bench.send("OBC.PING");
        bench.run(20);
        let new = bench.ground.packets.iter().filter(|p| p.id > last);
        let bytes: usize = new.map(|p| p.bytes.len()).sum();
        assert_eq!(counted(&bench) - before, bytes as u64, "{standard:?}");
        for m in bench.ground.traffic.messages() {
            let parts: f64 = Part::ALL.iter().map(|p| m.part(*p)).sum();
            assert!((parts - m.packet_size()).abs() < 1e-6, "{standard:?} {}", m.name);
        }
    }
}

#[test]
fn rates_and_overhead_match_a_calculation_by_hand() {
    let bench = Bench::new();
    let m = message(&bench, reports::PCU_1);
    // Six values of 4 bytes in a packet of 48, every second.
    assert_eq!((m.packet_size(), m.overhead_share()), (48.0, 0.5));
    for window in Window::ALL {
        let usage = TrafficView::new(&bench.ground.traffic, window, bench.now).usage(&m);
        assert!((usage.rate() - 384.0).abs() < 8.0, "{window:?} {}", usage.rate());
    }
}

#[test]
fn groups_add_up_to_the_same_total() {
    let bench = Bench::new();
    let view = TrafficView::new(&bench.ground.traffic, Window::OneHour, bench.now);
    let total = view.total(TM);
    for group in [Group::Subsystem, Group::App, Group::Message] {
        let rows = view.rows(group, |m| m.stream.direction() == TM);
        let sum = rows.iter().map(|r| r.usage).fold(Usage::default(), Usage::plus);
        assert_eq!((sum.bytes, sum.packets, sum.overhead), (total.bytes, total.packets, total.overhead));
        assert!(rows.windows(2).all(|r| r[0].usage.bytes >= r[1].usage.bytes));
    }
    let (bars, length) = view.bars();
    let messages: Vec<_> = bench.ground.traffic.messages().filter(|m| m.stream.direction() == TM).collect();
    let average: f64 =
        bars.iter().flat_map(|t| messages.iter().map(|m| view.bar_rate(m, *t))).sum::<f64>() / bars.len() as f64;
    assert!((average / total.rate() - 1.0).abs() < 0.05, "{average} {} {length}", total.rate());
    assert!(view.peak(TM) >= total.rate());
}

#[test]
fn an_unchanged_plan_costs_what_is_measured() {
    for standard in Standard::ALL {
        let bench = Bench::with(standard);
        let plan = DownlinkPlan::current(&bench.ground.report_periods);
        let planned = plan.totals(&bench.ground.traffic, bench.now).downlink;
        let measured = TrafficView::new(&bench.ground.traffic, Window::OneHour, bench.now).total(TM).rate();
        // Lost packets and the radio dropout are missing from the measurement.
        assert!((planned / measured - 1.0).abs() < 0.02, "{standard:?}: {planned} planned, {measured} measured");
    }
}

#[test]
fn a_plan_moves_the_load() {
    let bench = Bench::new();
    let mut plan = DownlinkPlan::current(&bench.ground.report_periods);
    let totals = |plan: &DownlinkPlan| plan.totals(&bench.ground.traffic, bench.now);
    let before = totals(&plan);
    plan.set_route(reports::SNS_3, Route::Store);
    let stored = totals(&plan);
    let rate = plan.rate(reports::SNS_3);
    assert!((before.downlink - stored.downlink - rate).abs() < 1e-6);
    assert_eq!(stored.stored_per_day, rate / 8.0 * 86_400.0);
    plan.set_period(reports::SNS_3, 10);
    assert!((totals(&plan).stored_per_day * 10.0 - stored.stored_per_day).abs() < 1.0);
    plan.set_route(reports::SNS_3, Route::Off);
    assert_eq!(totals(&plan).stored_per_day, 0.0);
    assert!(plan.to_csv().contains("ADC,SNS,\"TM[3,25] SID 3\",Raw sensor samples,Off,10,264"));
}

#[test]
fn findings_name_what_wastes_the_link() {
    let mut bench = Bench::new();
    let all = |b: &Bench| findings(&b.ground.traffic, &b.ground.report_periods, b.now);
    let found = all(&bench);
    let about = |name: &str, text: &str| found.iter().any(|f| f.about.contains(name) && f.text.contains(text));
    assert!(about("File directory", "same values"), "{found:?}");
    assert!(about("EPS BAT, Housekeeping report 1", "overhead"));
    assert!(!found.iter().any(|f| f.text.contains("never seen") || f.text.contains("Comes every")));
    assert!(found.windows(2).all(|f| f[0].saving >= f[1].saving));
    // Sent more often than the ground was told.
    bench.ground.report_periods[reports::PCU_1] = 5;
    assert!(all(&bench).iter().any(|f| f.about.contains("EPS PCU") && f.text.contains("but 5 s is planned")));
}

#[test]
fn a_new_period_changes_the_traffic_and_is_no_silence() {
    let mut bench = Bench::new();
    bench.send("EPS.SET_HK_PERIOD report=1 period=10");
    bench.run(5);
    assert_eq!(bench.ground.report_periods[reports::PCU_1], 10);
    let gaps = |b: &Bench| b.ground.packets.gaps().count();
    let before = message(&bench, reports::PCU_1).packets;
    let (gaps_before, events) = (gaps(&bench), bench.ground.events.len());
    bench.run(60);
    assert!((5..=7).contains(&(message(&bench, reports::PCU_1).packets - before)));
    assert!(gaps(&bench) - gaps_before <= 4, "{}", gaps(&bench) - gaps_before);
    let new = bench.ground.events.iter().skip(events);
    assert!(new.into_iter().all(|e| !e.text.contains("stopped")));
}

#[test]
fn the_same_report_costs_differently_in_each_standard() {
    let sizes = Standard::ALL.map(|s| report_length(s, reports::PCU_1).unwrap());
    // Six values of 4 bytes. cFS adds two counters, which are data as well.
    assert_eq!(sizes.map(|s| s.total()), [48, 42, 45]);
    assert_eq!(sizes.map(|s| s.values), [24, 26, 24]);
}
