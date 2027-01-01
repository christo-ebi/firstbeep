//! Finds the scripts of a mission and their tests, without running anything.

use std::path::Path;

use crate::plan::{Planned, Reader};
use crate::run::{AFTER, parse};

/// A file with tests.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Script {
    pub file: String,
    /// The comment at its beginning.
    pub about: String,
    pub tests: Vec<Test>,
    /// What happens after every test.
    pub after: Vec<Planned>,
    /// It sends critical commands, so a person has to agree before it runs.
    pub is_critical: bool,
    /// Why it cannot be used.
    pub problem: Option<String>,
}

#[derive(Clone, PartialEq, Debug, Default)]
pub struct Test {
    pub name: String,
    /// The text below the first line of the function.
    pub about: String,
    /// What it will do.
    pub steps: Vec<Planned>,
    /// The script itself, and the number of its first line.
    pub lines: Vec<String>,
    pub first_line: usize,
}

/// The scripts in a folder, by name. None if there is no such folder.
pub fn list(folder: &Path) -> Vec<Script> {
    let files = std::fs::read_dir(folder).into_iter().flatten().filter_map(|file| Some(file.ok()?.path()));
    let mut files: Vec<_> = files.filter(|path| path.extension().is_some_and(|e| e == "star")).collect();
    files.sort();
    files
        .iter()
        .filter_map(|path| {
            let file = path.file_name()?.to_str()?.to_string();
            Some(match std::fs::read_to_string(path) {
                Ok(text) => describe(file, &text),
                Err(e) => Script { file, problem: Some(e.to_string()), ..Script::default() },
            })
        })
        .collect()
}

fn describe(file: String, text: &str) -> Script {
    let parsed = parse(&file, text);
    let is_critical = text.lines().any(|line| {
        let code = line.split('#').next().unwrap_or_default().replace(' ', "");
        code.contains("critical=True")
    });
    let (tests, after, problem) = match &parsed {
        Ok(script) => {
            let reader = Reader::new(script);
            let mut tests = tests(text);
            for test in &mut tests {
                test.steps = reader.steps(&test.name).unwrap_or_default();
                if let Some((first, lines)) = reader.lines(&test.name) {
                    (test.first_line, test.lines) = (first, lines.lines().map(String::from).collect());
                }
            }
            (tests, reader.steps(AFTER).unwrap_or_default(), None)
        }
        Err(problem) => (tests(text), vec![], Some(format!("{problem:#}"))),
    };
    let about = text.lines().take_while(|line| line.starts_with('#'));
    let about = about.map(|line| line.trim_start_matches('#').trim()).collect::<Vec<_>>().join(" ");
    // It is shown as a heading.
    let about = about.trim_end_matches('.').to_string();
    Script { file, about, tests, after, is_critical, problem }
}

/// The functions whose names begin with `test_`, in the order of the file.
fn tests(text: &str) -> Vec<Test> {
    let mut lines = text.lines();
    let mut found = vec![];
    while let Some(line) = lines.next() {
        let Some(name) = line.strip_prefix("def ").and_then(|rest| rest.split('(').next()) else { continue };
        if !name.trim().starts_with("test_") {
            continue;
        }
        let below = lines.clone().next().map(str::trim).unwrap_or_default();
        let about = below.strip_prefix('"').map(|text| text.trim_matches('"').trim().to_string());
        found.push(Test { name: name.trim().into(), about: about.unwrap_or_default(), ..Test::default() });
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tests_are_found_in_order_with_their_texts() {
        let script = describe(
            "a.star".into(),
            "LIMIT = 3\n\ndef helper():\n    pass\n\ndef test_b():\n    \"EPS-1: B works\"\n    pass\n\ndef test_a():\n    pass\n",
        );
        let found: Vec<_> = script.tests.iter().map(|t| (t.name.as_str(), t.about.as_str())).collect();
        assert_eq!(found, [("test_b", "EPS-1: B works"), ("test_a", "")]);
        assert!(!script.is_critical && script.problem.is_none());
    }

    #[test]
    fn mistakes_and_critical_commands_are_seen_before_running() {
        assert!(describe("a.star".into(), "def test_a(:\n").problem.is_some_and(|p| p.contains("a.star:1")));
        assert!(describe("a.star".into(), "def test_a():\n    send(\"X.Y\", critical = True)\n").is_critical);
        assert!(!describe("a.star".into(), "def test_a():\n    pass # critical=True\n").is_critical);
    }
}
