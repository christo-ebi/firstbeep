//! `firstbeep check`: tells what is wrong with a mission file.

use std::path::Path;

use firstbeep_core::language::Runsheet;
use firstbeep_core::mission::{App, Command, Layout, Mission, Param, Report, Subsystem, file, folder, install};

pub fn run(path: &str) -> Result<(), String> {
    let file = folder::mission_file(Path::new(path));
    let mission = load(&file)?;
    install(mission);
    println!("{} ({}): no mistakes", mission.name, mission.standard.label());
    println!(
        "{} subsystems, {} apps, {} parameters, {} reports, {} commands",
        Subsystem::all().count(),
        App::all().count(),
        Param::all().count(),
        Report::all().count(),
        Command::all().count()
    );
    for note in notes(&file) {
        println!("Note: {note}");
    }
    Ok(())
}

/// What does not keep the mission from being used, but should be looked at.
fn notes(mission: &Path) -> Vec<String> {
    let bench = std::fs::read_to_string(folder::beside(mission, folder::BENCH)).unwrap_or_default();
    let mut notes: Vec<String> =
        Layout::problems(&bench).into_iter().map(|problem| format!("{}: {problem}", folder::BENCH)).collect();
    let files = std::fs::read_dir(folder::beside(mission, folder::RUNSHEETS)).into_iter().flatten();
    let mut files: Vec<_> = files.filter_map(|file| Some(file.ok()?.path())).collect();
    files.sort();
    for file in files.iter().filter(|file| file.extension().is_some_and(|end| end == "txt")) {
        let sheet = std::fs::read_to_string(file).map_err(|e| e.to_string());
        match sheet.and_then(|text| Runsheet::from_text(&text, 0, "")).map(|sheet| sheet.problems()) {
            Ok(0) => {}
            Ok(count) => notes.push(format!("{}: {count} lines to correct", file.display())),
            Err(problem) => notes.push(format!("{}: {problem}", file.display())),
        }
    }
    notes
}

/// The mission that a file or its folder describes.
pub fn load(path: &Path) -> Result<&'static Mission, String> {
    folder::Files::read(&folder::mission_file(path))?.load()
}

/// Reads a mission file, and lists its mistakes in the form that editors turn
/// into links.
pub fn read(text: &str, name: &str) -> Result<&'static Mission, String> {
    file::load(text).map_err(|problems| {
        let lines = problems.iter().map(|p| format!("{name}:{}:{}: {}\n", p.line, p.column, p.text));
        format!("{}{} to correct", lines.collect::<String>(), problems.len())
    })
}
