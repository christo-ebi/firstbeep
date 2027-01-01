//! What is recorded.

use std::time::{SystemTime, UNIX_EPOCH};

/// Something that crossed the link, exactly as it was.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Record {
    /// Counts up by one from 1 through the whole session.
    pub id: u64,
    /// When it arrived or was sent, in nanoseconds since 1970.
    pub t: i64,
    pub kind: RecordKind,
    /// The whole datagram. It can hold several packets, or none at all.
    pub bytes: Vec<u8>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RecordKind {
    /// Received from the spacecraft.
    Telemetry = 0,
    /// Sent to the spacecraft. It is stored first.
    Command = 1,
    /// Written down by a person. Nothing crossed the link.
    Note = 2,
    /// A line about a test that the server runs.
    Test = 3,
    /// How a queue, runsheet or procedure is going, or an alert.
    Run = 4,
    /// Who sends the next command.
    By = 5,
}

impl RecordKind {
    pub fn from_number(number: u8) -> Option<RecordKind> {
        let all = [
            RecordKind::Telemetry,
            RecordKind::Command,
            RecordKind::Note,
            RecordKind::Test,
            RecordKind::Run,
            RecordKind::By,
        ];
        all.into_iter().find(|kind| *kind as u8 == number)
    }
}

/// Something that happened to the recording itself.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Incident {
    pub t: i64,
    pub kind: IncidentKind,
    /// Datagrams or seconds, depending on the kind.
    pub count: u64,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum IncidentKind {
    /// The recorder started. `count` is the last record that was there before.
    Started = 0,
    /// The recorder was told to stop. Without this before the next start, it
    /// was killed or crashed.
    Stopped = 1,
    /// Datagrams that the system dropped, because nobody took them in time.
    DroppedBySystem = 2,
    /// Datagrams that were dropped because the disk was too slow.
    DroppedByQueue = 3,
    /// Records that could not be stored.
    NotStored = 4,
    /// A command was stored but could not be sent.
    NotSent = 5,
}

impl IncidentKind {
    pub const ALL: [IncidentKind; 6] = [
        IncidentKind::Started,
        IncidentKind::Stopped,
        IncidentKind::DroppedBySystem,
        IncidentKind::DroppedByQueue,
        IncidentKind::NotStored,
        IncidentKind::NotSent,
    ];

    pub fn from_number(number: u8) -> Option<IncidentKind> {
        IncidentKind::ALL.into_iter().find(|kind| *kind as u8 == number)
    }

    /// Whether something is missing because of it.
    pub fn is_loss(self) -> bool {
        matches!(self, IncidentKind::DroppedBySystem | IncidentKind::DroppedByQueue | IncidentKind::NotStored)
    }

    pub fn text(self, count: u64) -> String {
        match self {
            IncidentKind::Started => "The recorder started".into(),
            IncidentKind::Stopped => "The recorder was stopped".into(),
            IncidentKind::DroppedBySystem => format!("{count} datagrams lost: the recorder did not take them in time"),
            IncidentKind::DroppedByQueue => format!("{count} datagrams lost: the disk was too slow"),
            IncidentKind::NotStored => format!("{count} records could not be stored"),
            IncidentKind::NotSent => "A command could not be sent".into(),
        }
    }
}

/// Nanoseconds since 1970.
pub fn now() -> i64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
    i64::try_from(since.as_nanos()).unwrap_or(i64::MAX)
}

/// The time in seconds, as the rest of the program counts it.
pub fn seconds(t: i64) -> f64 {
    // Whole seconds apart, so that the fraction keeps its precision.
    t.div_euclid(1_000_000_000) as f64 + t.rem_euclid(1_000_000_000) as f64 / 1e9
}
