//! `firstbeep-server` connects the recorder with the screens.
//!
//! - `recorder`: talks to the recorder, and connects again if it is gone
//! - `hub`: passes records on to every screen, and gives commands their numbers
//! - `screen`: talks to one screen
//! - `sessions`: reads the present session and past ones
//! - `recordings`: starts, stops, copies and deletes them
//! - `mission_folder`: what the screens write next to the mission file
//! - `answers`: answers to such requests, and who may make them
//! - `access`: who is asking, and what they may do
//! - `control`: who has control, and handing it over
//! - `runner`: carries out queues, runsheets and procedures, and watches alerts
//! - `interfaces`: which networks the links use
//! - `link_start`: when the link is started again by itself
//! - `tests`: starts test scripts, each as a program of its own
//! - `web`: the web page, and all addresses
//!
//! It keeps nothing that matters: if it ends, the recorder goes on, and after a
//! restart everything is read from the session again.

mod access;
mod answers;
mod control;
mod hub;
mod interfaces;
mod link_start;
mod listen;
mod mission_folder;
mod options;
mod pipe;
mod recorder;
mod recordings;
mod runner;
mod screen;
mod sessions;
mod tests;
mod web;

use std::process::ExitCode;
use std::sync::Arc;

use firstbeep_core::mission::folder;
use firstbeep_link::{folder::chosen, paths};

use hub::Hub;
use options::Options;
use tests::Tests;

fn main() -> ExitCode {
    let words: Vec<String> = std::env::args().skip(1).collect();
    let options = match Options::read(&words) {
        Ok(options) => options,
        Err(problem) => {
            eprintln!("{problem}\n\n{}", options::USAGE);
            return ExitCode::from(2);
        }
    };
    match run(options) {
        Ok(()) => ExitCode::SUCCESS,
        Err(problem) => {
            eprintln!("firstbeep-server: {problem}");
            ExitCode::FAILURE
        }
    }
}

fn run(options: Options) -> Result<(), String> {
    let file = folder::mission_file(&options.mission);
    let files = folder::Files::read(&file)?;
    let mission = files.load().map_err(|mistakes| format!("the mission has mistakes\n{mistakes}"))?;
    let bench = std::fs::read_to_string(folder::beside(&file, folder::BENCH)).unwrap_or_default();
    let page = web::Page::load(&options.web).map_err(|e| format!("{}: {e}", options.web.display()))?;
    let sessions = options.sessions.clone().unwrap_or_else(paths::sessions);
    recordings::tidy(&chosen(&sessions));
    let hub = Arc::new(Hub::new(mission, files.text(), bench, sessions, Tests::new(file)));
    let socket = options.socket.clone().unwrap_or_else(paths::recorder_socket);
    recorder::start(hub.clone(), socket.clone())?;
    runner::start(hub.clone())?;

    let runtime = tokio::runtime::Runtime::new().map_err(|e| e.to_string())?;
    runtime.block_on(web::serve(hub, page, &options, &socket))
}
