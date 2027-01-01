//! What the recorder, the server and the screens share.
//!
//! - `record`: what is recorded
//! - `session`: the database of a session
//! - `folder`: where sessions are kept
//! - `protocol`: messages between recorder and server
//! - `web`: messages between server and screens
//! - `interface`: what is listened on, and where commands go
//! - `control`: who may command at the moment, a part of those
//!
//! Nothing here looks inside a packet. What the bytes mean is worked out by the
//! server, so that odd bytes cannot disturb a recording.

pub mod control;
#[cfg(feature = "database")]
pub mod folder;
pub mod interface;
#[cfg(feature = "database")]
pub mod paths;
pub mod protocol;
pub mod record;
#[cfg(feature = "database")]
pub mod session;
pub mod web;

pub use record::{Incident, IncidentKind, Record, RecordKind};
#[cfg(feature = "database")]
pub use session::{Reader, Writer};
