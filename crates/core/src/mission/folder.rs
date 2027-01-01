//! The folder of a mission. `missions/README.md` explains it to its authors.
//!
//! ```text
//! my-mission/
//!   mission.kdl            the spacecraft. Written by people
//!   bench.kdl              what the Bench page shows. Written by that page
//!   alerts.txt             what the server watches, one condition a line. Written by screens
//!   runsheets/*.txt        runsheets. Written by the Runsheets page, or by people
//!   tests/*.star           test scripts. Written by people
//!   tests/procedures.kdl   procedures, tests of one line a step. Written by people
//! ```

use std::path::{Path, PathBuf};

use super::Mission;
use super::file::load;

pub const MISSION: &str = "mission.kdl";
pub const BENCH: &str = "bench.kdl";
pub const RUNSHEETS: &str = "runsheets";
pub const ALERTS: &str = "alerts.txt";
pub const TESTS: &str = "tests";
const PROCEDURES: &str = "tests/procedures.kdl";

/// The mission file. People can name the folder or the file in it.
pub fn mission_file(path: &Path) -> PathBuf {
    if path.is_dir() { path.join(MISSION) } else { path.into() }
}

/// Something in the folder of a mission file.
pub fn beside(mission: &Path, name: &str) -> PathBuf {
    mission.parent().unwrap_or(Path::new(".")).join(name)
}

/// The files that say what the spacecraft is, as people wrote them.
pub struct Files(Vec<(PathBuf, String)>);

impl Files {
    pub fn read(mission: &Path) -> Result<Files, String> {
        let read = |path: PathBuf| match std::fs::read_to_string(&path) {
            Ok(text) => Ok((path, text)),
            Err(problem) => Err(format!("{} cannot be read: {problem}", path.display())),
        };
        let mut files = vec![read(mission.into())?];
        let procedures = beside(mission, PROCEDURES);
        if procedures.exists() {
            files.push(read(procedures)?);
        }
        Ok(Files(files))
    }

    /// All in one. This is what screens get, and what is kept with a recording.
    pub fn text(&self) -> String {
        let whole =
            |(_, text): &(PathBuf, String)| if text.ends_with('\n') { text.clone() } else { format!("{text}\n") };
        self.0.iter().map(whole).collect()
    }

    /// The mission, or its mistakes with their places in the files.
    pub fn load(&self) -> Result<&'static Mission, String> {
        load(&self.text()).map_err(|problems| {
            let place = |line: usize| {
                let mut before = 0;
                for (path, text) in &self.0 {
                    let lines = text.lines().count();
                    if line <= before + lines {
                        return format!("{}:{}", path.display(), line - before);
                    }
                    before += lines;
                }
                // Something is missing at the very end.
                self.0
                    .last()
                    .map_or(String::new(), |(path, text)| format!("{}:{}", path.display(), text.lines().count()))
            };
            let lines = problems.iter().map(|p| format!("{}:{}: {}\n", place(p.line), p.column, p.text));
            format!("{}{} to correct", lines.collect::<String>(), problems.len())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mistakes_are_found_in_the_file_they_are_in() {
        let folder = std::env::temp_dir().join(format!("firstbeep-mission-{}", std::process::id()));
        std::fs::create_dir_all(folder.join(TESTS)).unwrap();
        let mission = mission_file(&folder);
        let subsystem = "subsystem \"EPS\" { app \"A\" apid=1 { param \"T\" type=\"u8\"; }; }";
        std::fs::write(&mission, format!("mission \"M\" standard=\"pus\"\n{subsystem}")).unwrap();
        assert_eq!(Files::read(&mission).unwrap().load().unwrap().name, "M");
        std::fs::write(folder.join(PROCEDURES), "// one\nprocedure \"P\" subsystem=\"NO\" { step \"wait 1s\"; }\n")
            .unwrap();
        let mistakes = Files::read(&mission).unwrap().load().err().unwrap();
        assert!(mistakes.contains("procedures.kdl:2:1: There is no subsystem \"NO\""), "{mistakes}");
        std::fs::write(&mission, format!("mission \"M\" standard=\"no\"\n{subsystem}")).unwrap();
        assert!(Files::read(&mission).unwrap().load().err().unwrap().contains("mission.kdl:1:"));
        std::fs::remove_dir_all(&folder).unwrap();
        assert!(Files::read(&mission).is_err());
    }
}
