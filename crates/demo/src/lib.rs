//! Everything that makes the public demo, and nothing else uses it.
//!
//! The demo is the real app, unchanged. Instead of a server somewhere, it talks
//! to this one, which runs in the background of the same browser tab and has a
//! simulated spacecraft. It speaks the messages of the real server, so the app
//! cannot tell the difference. `web/demo.js` sits in between, and says on every
//! page that the data is simulated.
//!
//! - `server`: the connections, and what screens ask for
//! - `requests`: lists and files, such as recordings and runsheets
//! - `craft`: the spacecraft, and everything that crosses the link
//! - `desk`: queues, runsheets, procedures and alerts
//! - `trial`: test scripts, as far as a browser can run them
//! - `people`: you, and a colleague who sometimes wants control
//! - `shelf`: recordings to open, one of them from real flight software
//! - `scenarios`: what visitors can play
//! - `stage`: plays them
//! - `page`: what JavaScript calls

mod craft;
mod desk;
mod page;
mod people;
mod requests;
pub mod scenarios;
mod server;
mod shelf;
mod stage;
mod trial;

pub use requests::Reply;
pub use server::{Post, Server};
pub use shelf::Recording;
