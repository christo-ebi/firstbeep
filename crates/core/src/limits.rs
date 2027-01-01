//! How much is kept. Every list that grows with time has its limit here, so the
//! app's memory stays bounded however long it runs.
//!
//! The full record of a session belongs to the future server, not to memory.

/// Seconds of telemetry on the charts: four hours.
pub const HISTORY_SECONDS: usize = 4 * 3600;
/// Seconds removed at a time when the history is full.
pub const HISTORY_CUT: usize = 600;
/// Messages whose traffic is counted apart. More are counted together.
pub const TRAFFIC_MESSAGES: usize = 1_024;
pub const PACKETS: usize = 2_000;
/// Newest packets that are always kept, whatever they are.
pub const RECENT_PACKETS: usize = 200;
/// Damaged and missing packets, with their neighbours.
pub const GAPS: usize = 2_000;
pub const EVENTS: usize = 1_000;
pub const COMMANDS: usize = 2_000;
pub const SCHEDULED: usize = 500;
pub const NOTES: usize = 500;
/// Finished queues, runsheets and procedures.
pub const FINISHED_RUNS: usize = 100;
/// Steps of a test script that are shown. The recording has all of them.
pub const TEST_STEPS: usize = 2_000;
pub const RUNSHEET_LINES: usize = 500;
pub const ALERTS: usize = 100;
