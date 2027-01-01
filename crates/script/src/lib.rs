//! Test scripts, written in Starlark. `docs/TEST-SCRIPTS.md` explains them to
//! their authors.
//!
//! - `catalog`: finds the scripts of a mission and their tests
//! - `plan`: what a test will do, read from the script
//! - `bench`: what a script knows of the spacecraft, and how it waits
//! - `functions`: the functions a script can call
//! - `run`: carries out one test
//!
//! The program `firstbeep-script` around it is started by the server for each
//! test. A script that goes wrong badly enough to end its program ends nothing
//! else.
//!
//! A script sees the spacecraft through [`Ground`](firstbeep_core::ground::Ground),
//! like every screen, so it judges what a person would see.

mod bench;
mod catalog;
mod functions;
mod plan;
mod run;

pub use bench::Host;
pub use catalog::{Script, Test, list};
pub use plan::Planned;
pub use run::run;
