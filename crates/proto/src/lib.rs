//! Packets on the link to a spacecraft, and the standards that define them.
//!
//! Start with [`standard::PacketStandard`]: everything above this crate uses
//! that trait and never looks at the headers of one standard. This crate knows
//! nothing about a mission, a server or a screen.

pub mod checksum;
pub mod field;
pub mod packet;
pub mod standard;
pub mod time;

mod cfs;
mod fprime;
mod pus;

pub use cfs::{Cfs, CfsFormat};
pub use field::{Field, Part, PartSizes, header_fields};
pub use fprime::{FPrime, FPrimeFormat};
pub use packet::{Direction, MessageKey, PrimaryHeader};
pub use pus::{Pus, PusFormat};
pub use standard::{
    Ack, Capabilities, CommandPacket, CommandReport, DecodeError, EncodeError, EventReport, Failure, Integrity,
    MessageKind, PacketStandard, Reading, Request, Severity, Stage, Stages, Standard, TelemetryPacket,
};
pub use time::TimeFormat;
