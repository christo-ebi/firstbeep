//! Notices when an app or a whole unit goes quiet.

use crate::mission::{App, Origin, Report, Table, Unit};

/// Seconds without any packet before a unit counts as stopped. Single missing
/// packets are not a lost link.
const STOPPED_AFTER: f64 = 3.0;

pub(super) struct Links {
    /// When each app was last heard. None until its first packet.
    heard: Table<App, Option<f64>>,
    is_stopped: Table<Unit, bool>,
}

impl Links {
    pub fn new() -> Self {
        Links { heard: Table::filled(|| None), is_stopped: Table::filled(|| false) }
    }

    /// Notes a packet. Returns the unit if its telemetry had stopped.
    pub fn hear(&mut self, app: App, t: f64) -> Option<Unit> {
        self.heard[app] = Some(t);
        std::mem::take(&mut self.is_stopped[app.unit]).then_some(app.unit)
    }

    /// Apps whose heartbeat should have come by now and did not. `period` has
    /// the seconds between two reports.
    pub fn silent_apps(&self, second: f64, period: &Table<Report, u32>) -> Vec<App> {
        let heartbeats = Report::all().filter(|r| r.is_heartbeat() && r.app.unit.origin != Origin::Absent);
        let is_late = |r: &Report| self.heard[r.app].is_some_and(|t| second - t >= f64::from(period[*r]));
        heartbeats.filter(is_late).map(|r| r.app).collect()
    }

    /// Units from which nothing has come for a while. Each is reported once.
    pub fn newly_stopped(&mut self, second: f64, period: &Table<Report, u32>) -> Vec<Unit> {
        let is_quiet = |unit: Unit| {
            let last = unit.apps().filter_map(|app| self.heard[app]).fold(f64::NEG_INFINITY, f64::max);
            let ours = Report::all().filter(|r| r.app.unit == unit);
            // Reports that are only sent when something changes prove nothing.
            let regular = ours.map(|r| period[r]).filter(|period| *period > 0);
            let usual = regular.map(f64::from).fold(f64::INFINITY, f64::min);
            last.is_finite() && second - last >= STOPPED_AFTER.max(usual + 1.0)
        };
        let stopped: Vec<Unit> = Unit::all().filter(|u| !self.is_stopped[*u] && is_quiet(*u)).collect();
        stopped.iter().for_each(|unit| self.is_stopped[*unit] = true);
        stopped
    }

    pub fn is_silent(&self, unit: Unit) -> bool {
        self.is_stopped[unit]
    }

    /// After a time in which nobody listened, silence means nothing.
    pub fn forget_times(&mut self, now: f64) {
        self.heard.values_mut().flatten().for_each(|t| *t = now);
    }
}
