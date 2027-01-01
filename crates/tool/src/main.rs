//! `firstbeep`, for work without the screens.
//!
//! - `services`: starts and stops the recorder and the server
//! - `test`: runs test scripts
//! - `user`: who may sign in
//! - `check`: tells what is wrong with a mission
//! - `import-fprime`: makes a mission file from an F´ dictionary
//! - `check-recording`: tells what is missing in a recording
//! - `export`: writes a recording as tables
//! - `report`: writes what the tests of a recording showed, as a page to print

mod check;
mod export;
mod fprime;
mod inspect;
mod packet_counts;
mod report;
mod scripts;
mod services;
mod users;

use std::path::{Path, PathBuf};
use std::process::ExitCode;

const USAGE: &str = "\
Usage:
  firstbeep up [<mission folder>] [--listen <address:port>] [--allow-remote-commands]
      Starts the recorder and the server. Without a folder, it shows the
      demo with a simulated spacecraft

  firstbeep status
  firstbeep reload
      Reads the mission folder again. Recording goes on
  firstbeep down

  firstbeep test [<script>[:<test>] ...] [--critical] [--junit <file>] [--server <address:port>]
      Runs test scripts of the mission, or all of them, and ends with an error
      if one does not pass. --critical allows those that send critical commands

  firstbeep user add <name> --role viewer|operator|admin
  firstbeep user list
  firstbeep user role <name> viewer|operator|admin
  firstbeep user password <name>
  firstbeep user remove <name>
      Who may sign in, and what they may do. As soon as there is a user,
      everyone has to sign in. --users <file> names another file

  firstbeep check <mission folder>
      Tells what is wrong with a mission

  firstbeep import-fprime <dictionary.json> <mission.kdl>
      Makes a mission file from the dictionary of an F´ deployment

  firstbeep check-recording <session.db>
      Tells what is missing or damaged in a recording

  firstbeep export <session.db> <folder> [--mission <mission.kdl>]
      Writes values.csv, events.csv, commands.csv and tests.csv. Uses the mission file that
      was kept with the recording, unless another is given

  firstbeep report <session.db> <report.html> [--run <number>]
      Writes a report on the tests, procedures and runsheets of a recording, to
      print or to mail. With --run, only on one of them. Its number is that of
      its first record, and stands in the report on all

Recordings are in ~/.local/share/firstbeep/sessions";

fn main() -> ExitCode {
    let words: Vec<String> = std::env::args().skip(1).collect();
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    let result = match words[..] {
        ["up", ref options @ ..] => services::up(options),
        ["status"] => services::status(),
        ["reload"] => services::reload(),
        ["down"] => services::down(),
        ["test", ref options @ ..] => scripts::run(options),
        ["user", ref options @ ..] => users::run(options),
        ["check", path] => check::run(path),
        ["import-fprime", dictionary, mission] => fprime::run(Path::new(dictionary), Path::new(mission)),
        ["check-recording", path] => inspect::run(Path::new(path)),
        ["export", session, folder] => export::run(Path::new(session), Path::new(folder), None),
        ["export", session, folder, "--mission", mission] => {
            export::run(Path::new(session), Path::new(folder), Some(PathBuf::from(mission)))
        }
        ["report", session, page] => report::run(Path::new(session), Path::new(page), None),
        ["report", session, page, "--run", number] => match number.parse() {
            Ok(number) => report::run(Path::new(session), Path::new(page), Some(number)),
            Err(_) => Err(format!("{number} is no number of a run")),
        },
        [] | ["help" | "--help" | "-h"] => {
            println!("{USAGE}");
            Ok(())
        }
        _ => Err(USAGE.into()),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(problem) => {
            eprintln!("{problem}");
            ExitCode::FAILURE
        }
    }
}
