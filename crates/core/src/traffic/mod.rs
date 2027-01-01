//! How much of the link each message uses, and what could be saved.
//!
//! - [`TrafficMeter`] counts every packet that crosses the link, while it is
//!   received or sent.
//! - [`DownlinkPlan`] works out the load for another choice of reports.
//! - [`LinkProfile`] adds the frames and coding around the packets.
//! - [`findings`] points at messages that are worth a look.
//!
//! Traffic between subsystems on board does not cross this link and is not counted.

mod findings;
mod link;
mod meter;
mod plan;
mod ring;
mod view;

pub use findings::{Finding, findings};
pub use link::{Coding, LinkBudget, LinkProfile, UplinkFrame};
pub use meter::{MessageTraffic, Stream, TrafficMeter};
pub use plan::{DownlinkPlan, PlanTotals, PlannedReport, Route};
pub use view::{Group, Row, TrafficView, Usage, Window};

/// Bits per second for people: `3.42 kbit/s`.
pub fn rate_text(bits: f64) -> String {
    match bits {
        b if b >= 1e6 => format!("{:.2} Mbit/s", b / 1e6),
        b if b >= 1e3 => format!("{:.2} kbit/s", b / 1e3),
        // Rare messages, such as events.
        b if b > 0.0 && b < 9.95 => format!("{b:.1} bit/s"),
        b => format!("{:.0} bit/s", b.abs()),
    }
}

/// Bytes for people: `1.20 MB`.
pub fn size_text(bytes: f64) -> String {
    match bytes {
        b if b >= 1e9 => format!("{:.2} GB", b / 1e9),
        b if b >= 1e6 => format!("{:.2} MB", b / 1e6),
        b if b >= 1e3 => format!("{:.1} kB", b / 1e3),
        b => format!("{:.0} B", b.abs()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_read_well() {
        assert_eq!((rate_text(384.0), rate_text(3_421.0)), ("384 bit/s".into(), "3.42 kbit/s".into()));
        assert_eq!((rate_text(0.35), rate_text(-0.0)), ("0.3 bit/s".into(), "0 bit/s".into()));
        assert_eq!((size_text(48.0), size_text(1_200_000.0)), ("48 B".into(), "1.20 MB".into()));
    }
}
