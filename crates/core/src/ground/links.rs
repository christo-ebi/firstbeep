//! Notices when an app or a whole subsystem goes quiet.

use crate::mission::{App, Origin, Report, Subsystem, Table};

/// Seconds without any packet before a subsystem counts as stopped. Single missing
/// packets are not a lost link.
const STOPPED_AFTER: f64 = 3.0;

pub(super) struct Links {
    /// When each app was last heard. None until its first packet.
    heard: Table<App, Option<f64>>,
    is_stopped: Table<Subsystem, bool>,
}

impl Links {
    pub fn new() -> Self {
        Links { heard: Table::filled(|| None), is_stopped: Table::filled(|| false) }
    }

    /// Notes a packet. Returns the subsystem if its telemetry had stopped.
    pub fn hear(&mut self, app: App, t: f64) -> Option<Subsystem> {
        self.heard[app] = Some(t);
        std::mem::take(&mut self.is_stopped[app.subsystem]).then_some(app.subsystem)
    }

    /// Apps whose heartbeat should have come by now and did not. `period` has
    /// the seconds between two reports.
    pub fn silent_apps(&self, second: f64, period: &Table<Report, u32>) -> Vec<App> {
        let heartbeats = Report::all().filter(|r| r.is_heartbeat() && r.app.subsystem.origin != Origin::Absent);
        // Once each time that one was due, not each second.
        let is_late = |r: &Report| {
            let usual = f64::from(period[*r]).max(1.0);
            self.heard[r.app].is_some_and(|t| second - t >= usual && (second - t) % usual < 1.0)
        };
        heartbeats.filter(is_late).map(|r| r.app).collect()
    }

    /// Subsystems from which nothing has come for a while. Each is reported once.
    pub fn newly_stopped(&mut self, second: f64, period: &Table<Report, u32>) -> Vec<Subsystem> {
        let is_quiet = |subsystem: Subsystem| {
            let last = subsystem.apps().filter_map(|app| self.heard[app]).fold(f64::NEG_INFINITY, f64::max);
            let ours = Report::all().filter(|r| r.app.subsystem == subsystem);
            // Reports that are only sent when something changes prove nothing.
            let regular = ours.map(|r| period[r]).filter(|period| *period > 0);
            let usual = regular.map(f64::from).fold(f64::INFINITY, f64::min);
            last.is_finite() && second - last >= STOPPED_AFTER.max(usual + 1.0)
        };
        let stopped: Vec<Subsystem> = Subsystem::all().filter(|u| !self.is_stopped[*u] && is_quiet(*u)).collect();
        stopped.iter().for_each(|subsystem| self.is_stopped[*subsystem] = true);
        stopped
    }

    pub fn is_silent(&self, subsystem: Subsystem) -> bool {
        self.is_stopped[subsystem]
    }

    /// After a time in which nobody listened, silence means nothing.
    pub fn forget_times(&mut self, now: f64) {
        self.heard.values_mut().flatten().for_each(|t| *t = now);
    }
}
