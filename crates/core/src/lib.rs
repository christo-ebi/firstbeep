//! What the app knows and does, apart from showing it. Nothing here needs a
//! browser, so all of it can be tested directly.
//!
//! - [`mission`]: the spacecraft. Subsystems, apps, parameters, commands, messages.
//! - [`language`]: what people type: commands, checks, queues, runsheet lines.
//! - [`ground`]: turns packets into telemetry, events and command results.
//! - [`run`]: carries out queues, runsheets and test procedures.
//! - [`traffic`]: how much of the link each message uses, and planning it.
//! - [`commander`]: gives the commands of several screens their numbers.
//! - [`source`]: the link that packets travel over.

pub mod bounded;
pub mod commander;
pub mod format;
pub mod ground;
pub mod language;
pub mod limits;
pub mod mission;
pub mod run;
pub mod source;
pub mod traffic;
pub mod wire;

pub use firstbeep_proto as proto;
