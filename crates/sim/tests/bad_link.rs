//! A link that loses datagrams, delivers them twice and in the wrong order.
#![allow(clippy::unwrap_used, clippy::indexing_slicing, reason = "a test may stop at the first surprise")]

mod common;

use std::sync::{Arc, Mutex};

use common::START;
use firstbeep_core::ground::{Ground, Outcome};
use firstbeep_core::language::parse;
use firstbeep_core::mission::demo::{apps, params};
use firstbeep_core::mission::messages::report_key;
use firstbeep_core::mission::{Report, packets, use_standard};
use firstbeep_core::proto::{Standard, TelemetryPacket};
use firstbeep_core::source::{Crossing, DataSource, Received};
use firstbeep_sim::Simulator;

/// Does to each packet what a bad network might, the same way in every run.
struct BadLink {
    spacecraft: Simulator,
    dice: u32,
    /// Out of 100 packets, how many are lost, doubled, and overtaken.
    rates: [u32; 3],
    held: Option<Received>,
    done: Arc<Mutex<[u32; 3]>>,
}

impl BadLink {
    fn roll(&mut self) -> u32 {
        self.dice ^= self.dice << 13;
        self.dice ^= self.dice >> 17;
        self.dice ^= self.dice << 5;
        self.dice % 100
    }
}

impl DataSource for BadLink {
    fn send(&mut self, packet: &[u8], now: f64) {
        self.spacecraft.send(packet, now);
    }

    fn receive(&mut self, now: f64) -> Vec<Received> {
        let mut arrived = vec![];
        for packet in self.spacecraft.receive(now) {
            let [lost, doubled, overtaken] = self.rates;
            let roll = self.roll();
            let mut done = self.done.lock().unwrap();
            if roll < lost {
                done[0] += 1;
            } else if roll < lost + doubled {
                done[1] += 1;
                arrived.extend([packet.clone(), packet]);
            } else if roll < lost + doubled + overtaken && self.held.is_none() {
                done[2] += 1;
                self.held = Some(packet);
            } else {
                arrived.push(packet);
                arrived.extend(self.held.take().map(|held| Received { t: now, ..held }));
            }
        }
        arrived
    }
}

/// Runs for ten minutes with a command every few seconds.
fn run(standard: Standard, rates: [u32; 3]) -> (Ground, [u32; 3]) {
    use_standard(standard);
    let done = Arc::new(Mutex::new([0; 3]));
    let link = BadLink { spacecraft: Simulator::new(START), dice: 0x9E37_79B9, rates, held: None, done: done.clone() };
    let mut ground = Ground::new(Box::new(link), START);
    let mut now = START;
    for step in 0..2_400 {
        now += 0.25;
        ground.poll(now);
        if step % 24 == 12 {
            let state = if step % 48 == 12 { "ON" } else { "OFF" };
            ground.send(parse(&format!("EPS.SET_HEATER state={state}")).unwrap(), now);
        }
    }
    let done = *done.lock().unwrap();
    (ground, done)
}

#[test]
fn nothing_wrong_is_shown_whatever_the_link_does() {
    for standard in Standard::ALL {
        let (ground, done) = run(standard, [5, 5, 5]);
        assert!(done.iter().all(|n| *n > 30), "{standard:?}: {done:?}");
        // Values stay those of the spacecraft: about 28 V all the time.
        let voltages = ground.history.since(params::BUS_V, START);
        assert!(voltages.iter().filter(|v| !v.is_nan()).all(|v| (27.0..29.5).contains(v)), "{standard:?}");
        assert!(ground.commands.iter().count() >= 90);
    }
}

/// Sends housekeeping with chosen sequence counts, one a second from the first second on.
struct Chosen(Vec<u16>, f64);

impl DataSource for Chosen {
    fn receive(&mut self, now: f64) -> Vec<Received> {
        let report = Report::all().find(|report| report.app == apps::PCU && report.has_values()).unwrap();
        let mut due = vec![];
        while !self.0.is_empty() && self.1 <= now {
            let data = vec![self.0.len() as u8; report.value_bytes()];
            let packet =
                TelemetryPacket { key: report_key(report), count: self.0.remove(0), time: self.1, data: &data };
            let bytes = packets().encode_telemetry(&packet).unwrap();
            due.push(Received { t: self.1, what: Crossing::Telemetry, bytes });
            self.1 += 1.0;
        }
        due
    }

    fn send(&mut self, _: &[u8], _: f64) {}
}

fn lost_and_received(counts: Vec<u16>) -> (u32, u32) {
    let seconds = counts.len();
    let mut ground = Ground::new(Box::new(Chosen(counts, START + 1.0)), START);
    (1..=seconds * 4).for_each(|i| ground.poll(START + i as f64 * 0.25));
    let totals = ground.history.recent_packets(apps::PCU, 100);
    (totals.lost, totals.received)
}

#[test]
fn every_lost_packet_is_counted_and_a_count_that_stands_still_loses_none() {
    use_standard(Standard::Pus);
    for lost in [1, 2, 8, 300, 3000] {
        assert_eq!(lost_and_received(vec![10, 11, 12 + lost, 13 + lost]), (lost.into(), 4), "{lost}");
    }
    // Around the end of the 14 bits, and after a restart, which loses nothing.
    assert_eq!(lost_and_received(vec![16_382, 16_383, 0, 1]), (0, 4));
    assert_eq!(lost_and_received(vec![9_000, 9_001, 0, 1]), (0, 4));
    // An app that never counts is not one packet that comes again and again.
    assert_eq!(lost_and_received(vec![0, 0, 0, 0]), (0, 4));
}

#[test]
fn a_clock_that_jumps_by_centuries_stops_nothing() {
    use_standard(Standard::Pus);
    let mut ground = Ground::new(Box::new(Chosen(vec![1, 2, 3], START + 1.0)), START);
    (1..=5).for_each(|i| ground.poll(START + f64::from(i)));
    ground.poll(START + 9e9);
    assert!(ground.history.last_t() >= START + 9e9 - 1.0 && ground.history.latest(params::BUS_V).is_nan());
}

#[test]
fn a_datagram_that_comes_twice_is_believed_once() {
    for standard in Standard::ALL {
        let (ground, done) = run(standard, [0, 30, 0]);
        let again = ground.packets.iter().filter(|packet| packet.name.ends_with("received again")).count();
        assert!(again > 0 && done[1] > 100, "{standard:?}: {done:?}");
        // The simulator itself loses a packet now and then.
        let usual = run(standard, [0; 3]).0.packets.gaps().count();
        assert_eq!(ground.packets.gaps().count(), usual, "{standard:?}");
        // Every command has its own answer, and none was left over or failed.
        let open = |outcome| matches!(outcome, Outcome::Failed | Outcome::TimedOut);
        let bad: Vec<_> = ground.commands.iter().filter(|c| open(c.outcome)).map(|c| c.summary()).collect();
        assert!(bad.is_empty(), "{standard:?}: {bad:?}");
    }
}

#[test]
fn lost_packets_are_counted_and_overtaken_ones_only_once() {
    let missing = |rates| {
        let (ground, done) = run(Standard::Pus, rates);
        (ground.packets.gaps().count(), done)
    };
    let (gaps, [lost, ..]) = missing([5, 0, 0]);
    // Some losses follow each other and make one gap.
    assert!(gaps > lost as usize * 8 / 10 && gaps <= lost as usize + 5, "{gaps} gaps, {lost} lost");
    let (gaps, [_, _, overtaken]) = missing([0, 0, 5]);
    assert!(gaps <= overtaken as usize, "{gaps} gaps, {overtaken} overtaken");
}
