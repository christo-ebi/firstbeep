//! Runs for a simulated day, in every packet standard. Slow, so it is only run
//! when asked for:
//!
//! ```text
//! cargo test --release -p firstbeep-sim --test soak -- --ignored --nocapture
//! ```

#![allow(clippy::indexing_slicing, clippy::unwrap_used, reason = "a test may stop at the first surprise")]

mod common;

use std::time::Instant;

use common::Bench;
use firstbeep_core::limits;
use firstbeep_core::proto::Standard;
use firstbeep_core::traffic::findings;
use firstbeep_sim::PROBLEMS;

/// Memory of this process in megabytes. Zero where the system does not tell.
fn memory() -> f64 {
    let pages = std::fs::read_to_string("/proc/self/statm").unwrap_or_default();
    pages.split(' ').nth(1).and_then(|p| p.parse::<f64>().ok()).unwrap_or(0.0) * 4096.0 / 1e6
}

fn a_day(standard: Standard) {
    let mut bench = Bench::with(standard);
    let started = Instant::now();
    let mut after = vec![];
    for hour in 1..=24 {
        for _ in 0..12 {
            bench.send("EPS.SET_HEATER state=ON");
            bench.send("COM.SET_TX_POWER power=30");
            bench.ground.note("soak".into(), None, bench.now);
            bench.play(PROBLEMS[hour % PROBLEMS.len()].effect());
            bench.run(300);
            bench.send("EPS.SET_HEATER state=OFF");
        }
        let _ = findings(&bench.ground.traffic, &bench.ground.report_periods, bench.now);
        if hour % 6 == 0 {
            after.push(memory());
        }
    }
    let per_second = started.elapsed().as_secs_f64() * 1e6 / 86_400.0;
    println!("{standard:?}: {after:.1?} MB after 6, 12, 18 and 24 h, {per_second:.0} µs per second of data");
    let ground = &bench.ground;
    assert!(ground.packets.len() <= limits::PACKETS && ground.events.len() <= limits::EVENTS);
    assert!(ground.commands.iter().count() <= limits::COMMANDS && ground.notes.len() <= limits::NOTES);
    assert!(
        ground.history.since(firstbeep_core::mission::demo::params::BUS_V, 0.0).len()
            <= limits::HISTORY_SECONDS + limits::HISTORY_CUT
    );
    // The lists are full after a few hours. From then on it must stay level.
    let (half, whole) = (after[1], after[3]);
    assert!(whole <= half + 3.0, "{standard:?} grew from {half:.1} to {whole:.1} MB");
}

#[test]
#[ignore = "takes about a minute"]
fn a_day_does_not_fill_the_memory() {
    Standard::ALL.into_iter().for_each(a_day);
}
