//! Reports: telemetry that an app sends regularly.

use super::{App, Param, handle, packets};

/// Place of a value in a report.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Slot {
    pub param: Param,
    /// First bit, counted from the start of the values.
    pub bit: u32,
}

/// What a report carries.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Contents {
    /// Values of parameters, and how many bytes they take together.
    Values { slots: &'static [Slot], bytes: u16 },
    /// Bytes that this app does not take apart, such as tables and samples.
    Block { bytes: u16, changes: bool },
    /// A text with its length in front.
    Text,
}

pub struct ReportDef {
    pub app: App,
    /// PUS: the structure ID (SID). Unique within an app.
    pub number: u16,
    /// cFS: its message ID. F´: the ID of its packet. None where the mission
    /// follows the rule of the demonstration.
    pub code: Option<u32>,
    /// F´: a telemetry channel, not a packet.
    pub is_channel: bool,
    pub name: &'static str,
    /// Usual seconds between two reports. 0 if it is sent when something changes.
    pub period: u32,
    pub contents: Contents,
}

handle! {
    Report for ReportDef in reports
}

impl Report {
    /// Bytes of values in one report.
    pub fn value_bytes(self) -> usize {
        match self.contents {
            Contents::Values { bytes, .. } | Contents::Block { bytes, .. } => usize::from(bytes),
            Contents::Text => 0,
        }
    }

    /// Bytes that it takes at the start of `data`.
    pub fn length_in(self, data: &[u8]) -> Option<usize> {
        match self.contents {
            Contents::Text => packets().text(data).map(|(_, rest)| data.len() - rest.len()),
            _ => Some(self.value_bytes()),
        }
    }

    /// Whether it carries values that can be shown.
    pub fn has_values(self) -> bool {
        matches!(self.contents, Contents::Values { .. })
    }

    /// The app's main report, whose silence means that the app is silent.
    pub fn is_heartbeat(self) -> bool {
        self.number == 1 && self.period > 0
    }
}

impl std::fmt::Debug for Report {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{:?} report {}", self.app, self.number)
    }
}
