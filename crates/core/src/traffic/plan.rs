use firstbeep_proto::Direction;

use super::meter::{MessageTraffic, TrafficMeter};
use super::view::{TrafficView, Window};
use crate::mission::messages::report_length;
use crate::mission::{Origin, Report, Table, standard};

const DAY: f64 = 86_400.0;

/// What happens to a report on board.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Route {
    /// Sent to the ground as it is made.
    Downlink,
    /// Kept on board, and sent later.
    Store,
    Off,
}

impl Route {
    pub const ALL: [Route; 3] = [Route::Downlink, Route::Store, Route::Off];

    pub fn label(self) -> &'static str {
        match self {
            Route::Downlink => "Downlink",
            Route::Store => "Store",
            Route::Off => "Off",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct PlannedReport {
    pub route: Route,
    /// Seconds between two reports.
    pub period: u32,
}

/// Which reports to send, store or leave out, and how often. It only computes:
/// nothing is sent to the spacecraft.
#[derive(Clone, PartialEq, Debug)]
pub struct DownlinkPlan {
    reports: Table<Report, PlannedReport>,
}

/// Load that a plan leads to.
#[derive(Clone, Copy, PartialEq, Default, Debug)]
pub struct PlanTotals {
    /// Bits per second sent live, with everything that is not a report.
    pub downlink: f64,
    /// Part of it that is not a planned report: events, answers and the like.
    pub unplanned: f64,
    /// Bytes stored on board per day.
    pub stored_per_day: f64,
}

pub const LONGEST_PERIOD: u32 = 3600;

impl DownlinkPlan {
    /// The reports as they are sent now.
    pub fn current(periods: &Table<Report, u32>) -> DownlinkPlan {
        let mut reports = Table::filled(|| PlannedReport { route: Route::Downlink, period: 1 });
        for report in Report::all() {
            reports[report].period = periods[report].max(1);
            // Nothing comes from a subsystem that is not connected.
            if report.app.subsystem.origin == Origin::Absent {
                reports[report].route = Route::Off;
            }
        }
        DownlinkPlan { reports }
    }

    pub fn get(&self, report: Report) -> PlannedReport {
        self.reports[report]
    }

    pub fn set_route(&mut self, report: Report, route: Route) {
        self.reports[report].route = route;
    }

    pub fn set_period(&mut self, report: Report, period: u32) {
        self.reports[report].period = period.clamp(1, LONGEST_PERIOD);
    }

    /// Bits per second that a report makes, wherever it goes.
    pub fn rate(&self, report: Report) -> f64 {
        let bytes = report_length(standard(), report).map_or(0, |sizes| sizes.total());
        f64::from(bytes) * 8.0 / f64::from(self.reports[report].period)
    }

    pub fn totals(&self, meter: &TrafficMeter, now: f64) -> PlanTotals {
        let sum = |route: Route| -> f64 {
            Report::all().filter(|r| self.reports[*r].route == route).map(|r| self.rate(r)).sum()
        };
        let unplanned = unplanned_rate(meter, now);
        PlanTotals {
            downlink: sum(Route::Downlink) + unplanned,
            unplanned,
            stored_per_day: sum(Route::Store) / 8.0 * DAY,
        }
    }

    /// The plan as a table for other tools.
    pub fn to_csv(&self) -> String {
        let mut csv = String::from("subsystem,app,message,report,route,period_s,bytes,bit_per_s\n");
        for report in Report::all() {
            let PlannedReport { route, period } = self.reports[report];
            let label =
                firstbeep_proto::Standard::packets(standard()).label(&crate::mission::messages::report_key(report));
            let bytes = report_length(standard(), report).map_or(0, |sizes| sizes.total());
            csv.push_str(&format!(
                "{},{},\"{label}\",{},{},{period},{bytes},{:.1}\n",
                report.app.subsystem.key,
                report.app.key,
                report.name,
                route.label(),
                self.rate(report)
            ));
        }
        csv
    }
}

/// Telemetry that is not a report, over the last hour. It cannot be planned.
fn unplanned_rate(meter: &TrafficMeter, now: f64) -> f64 {
    let view = TrafficView::new(meter, Window::OneHour, now);
    let is_unplanned = |m: &&MessageTraffic| m.stream.direction() == Direction::Telemetry && m.report().is_none();
    // Damaged packets were reports. Counting them again would be wrong.
    let is_message = |m: &&MessageTraffic| matches!(m.stream, super::Stream::Message(_) | super::Stream::Foreign(..));
    meter.messages().filter(is_unplanned).filter(is_message).map(|m| view.usage(m).rate()).sum()
}
