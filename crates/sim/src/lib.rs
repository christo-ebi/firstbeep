//! A simulated spacecraft. It takes command packets and answers with telemetry
//! packets, as hardware would. It knows nothing about the ground: everything on
//! screen is worked out from the bytes it sends.
//!
//! - this file: the clock and the link
//! - `commands`: receives, checks and carries out commands
//! - `telemetry`: makes values and sends reports
//! - `effects`: what can go wrong, or happen besides commands
//! - `history`: an eventful hour before the present

mod commands;
mod effects;
pub mod history;
mod random;
mod telemetry;

use std::collections::HashMap;

use firstbeep_core::mission::{App, Param, Report, Subsystem, Table, messages, packets};
use firstbeep_core::proto::packet::next_count;
use firstbeep_core::proto::{EncodeError, EventReport, Severity};
use firstbeep_core::source::{Crossing, DataSource, Received};

use commands::{Running, Scheduled};
use effects::Active;
pub use effects::{Effect, PROBLEMS, Problem};
use random::Random;

/// After a longer pause only the last part is simulated.
const LONGEST_CATCH_UP: f64 = 60.0;

pub struct Simulator {
    /// Last second for which telemetry was made.
    clock: f64,
    /// Packets on their way to the ground.
    outbox: Vec<Received>,
    /// Sequence count of the next packet per APID.
    counts: HashMap<u16, u16>,
    random: Random,

    /// Present value of each parameter, and the one it moves to.
    level: Table<Param, f64>,
    target: Table<Param, f64>,
    /// What the sensors say: the level, with a swing and some noise.
    values: Table<Param, f64>,
    active: Vec<Active>,
    /// Effects that are still to come, and when.
    planned: Vec<(f64, Effect)>,
    /// A subsystem sends and receives nothing before this time.
    offline_until: Table<Subsystem, f64>,
    /// Seconds between two reports.
    periods: Table<Report, u32>,

    running: Vec<Running>,
    schedule: Vec<Scheduled>,
    schedule_is_on: bool,
    /// Accepted and refused commands per app, as cFS apps count them.
    counters: Table<App, (u8, u8)>,
}

impl Simulator {
    pub fn new(start: f64) -> Self {
        let mut level = Table::filled(|| 0.0);
        Param::all().for_each(|p| level[p] = p.usual);
        let mut periods = Table::filled(|| 1);
        Report::all().for_each(|r| periods[r] = r.period);
        Simulator {
            periods,
            clock: start.floor() - 1.0,
            outbox: vec![],
            counts: HashMap::new(),
            random: Random::new(),
            target: level.clone(),
            values: level.clone(),
            level,
            active: vec![],
            planned: vec![],
            offline_until: Table::filled(|| 0.0),
            running: vec![],
            schedule: vec![],
            schedule_is_on: true,
            counters: Table::filled(|| (0, 0)),
        }
    }

    /// Last second for which telemetry was made.
    pub fn clock(&self) -> f64 {
        self.clock
    }

    /// Turns a subsystem off for a while.
    fn switch_off(&mut self, subsystem: Subsystem, until: f64) {
        self.offline_until[subsystem] = until;
    }

    /// Sends a packet with the next sequence count of its APID. The count is
    /// not known before the packet is built, as it depends on the APID that the
    /// packet standard chooses. Returns nothing if the standard has no such
    /// packet.
    fn transmit(&mut self, t: f64, encode: impl Fn(u16) -> Result<Vec<u8>, EncodeError>) -> Option<()> {
        let apid = packets().read(&encode(0).ok()?).ok()?.header.apid;
        let bytes = encode(self.take_count(apid)).ok()?;
        self.outbox.push(Received { t, what: Crossing::Telemetry, bytes });
        Some(())
    }

    fn take_count(&mut self, apid: u16) -> u16 {
        let count = self.counts.entry(apid).or_insert(0);
        let taken = *count;
        *count = next_count(taken);
        taken
    }

    fn send_event(&mut self, t: f64, param: Param, severity: Severity, text: String) {
        let event = EventReport {
            id: messages::event_id(param, severity),
            severity: Some(severity),
            app: Some(messages::event_app_name(param.app)),
            native: None,
            text,
        };
        self.transmit(t, |count| packets().encode_event(param.app.apid, &event, count, t));
    }
}

impl DataSource for Simulator {
    fn send(&mut self, packet: &[u8], now: f64) {
        self.accept(packet, now);
    }

    fn receive(&mut self, now: f64) -> Vec<Received> {
        if now - self.clock > LONGEST_CATCH_UP {
            self.clock = (now - LONGEST_CATCH_UP).floor();
        }
        while self.clock + 1.0 <= now {
            self.clock += 1.0;
            self.play_planned(self.clock);
            self.carry_out(self.clock);
            self.send_telemetry(self.clock);
        }
        self.carry_out(now);
        std::mem::take(&mut self.outbox)
    }
}
