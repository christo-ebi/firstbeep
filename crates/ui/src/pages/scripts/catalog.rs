//! What the server knows about the test scripts.

use std::rc::Rc;

/// A step that a test will take.
#[derive(Clone, PartialEq, Debug)]
pub struct Planned {
    /// Steps within a loop, a condition or a function are one deeper.
    pub depth: usize,
    /// Line of the script. 0 if it is not known.
    pub line: usize,
    pub kind: String,
    pub text: String,
    pub note: String,
}

#[derive(Clone, PartialEq, Debug, Default)]
pub struct Test {
    pub file: String,
    pub name: String,
    pub about: String,
    pub is_critical: bool,
    pub steps: Vec<Planned>,
    /// What happens after it, however it ends.
    pub after: Rc<Vec<Planned>>,
    /// The script itself, with the numbers of its lines.
    pub lines: Vec<(usize, String)>,
}

impl Test {
    /// What the test is about, or its name if the script does not say.
    pub fn title(&self) -> String {
        if self.about.is_empty() { self.name.clone() } else { self.about.clone() }
    }

    pub fn key(&self) -> Key {
        (self.file.clone(), self.name.clone())
    }
}

/// Names a test among all others: its file and its function.
pub type Key = (String, String);

/// A file with tests.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Script {
    pub file: String,
    pub about: String,
    pub is_critical: bool,
    pub tests: Vec<Test>,
}

#[derive(Clone, PartialEq, Default)]
pub struct Catalog {
    pub scripts: Vec<Script>,
    /// Scripts that cannot be read, and why.
    pub broken: Vec<(String, String)>,
}

impl Catalog {
    /// Reads the server's list. A line for each script, followed by its tests,
    /// each with its steps and the lines of its function.
    pub fn read(text: &str) -> Catalog {
        let mut catalog = Catalog::default();
        // None within a script that is broken.
        let mut script: Option<Script> = None;
        let mut after: Option<Vec<Planned>> = None;
        for line in text.lines() {
            let cells: Vec<&str> = line.split('\t').collect();
            if let ["script", name, kind, problem] = cells[..] {
                catalog.add(script.take(), after.take());
                if problem.is_empty() {
                    script = Some(Script { file: name.into(), is_critical: kind == "critical", ..Script::default() });
                } else {
                    catalog.broken.push((name.into(), problem.into()));
                }
                continue;
            }
            let Some(script) = &mut script else { continue };
            match cells[..] {
                ["about", about] => script.about = about.into(),
                ["test", name, about] => {
                    let (file, is_critical) = (script.file.clone(), script.is_critical);
                    let (name, about) = (name.into(), about.into());
                    script.tests.push(Test { file, name, about, is_critical, ..Test::default() });
                }
                ["after"] => after = Some(vec![]),
                ["step", depth, line, kind, text, note] => {
                    let (depth, line) = (depth.parse().unwrap_or(0), line.parse().unwrap_or(0));
                    let step = Planned { depth, line, kind: kind.into(), text: text.into(), note: note.into() };
                    let steps = after.as_mut().or(script.tests.last_mut().map(|test| &mut test.steps));
                    steps.into_iter().for_each(|steps| steps.push(step.clone()));
                }
                ["line", number, text] => {
                    let line = (number.parse().unwrap_or(0), text.to_string());
                    script.tests.last_mut().into_iter().for_each(|test| test.lines.push(line.clone()));
                }
                _ => {}
            }
        }
        catalog.add(script, after);
        catalog
    }

    fn add(&mut self, script: Option<Script>, after: Option<Vec<Planned>>) {
        let Some(mut script) = script else { return };
        let after = Rc::new(after.unwrap_or_default());
        script.tests.iter_mut().for_each(|test| test.after = after.clone());
        self.scripts.push(script);
    }

    pub fn tests(&self) -> impl Iterator<Item = &Test> {
        self.scripts.iter().flat_map(|script| &script.tests)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_list_of_the_server_is_read() {
        let text = "script\ta.star\tcritical\t\nabout\tFirst\ntest\ttest_a\tEPS-1: it works\n\
                    step\t1\t4\tsend\tSend EPS.PING\tmust fail\nline\t3\tdef test_a():\nline\t4\t    x\n\
                    test\ttest_b\t\nafter\nstep\t0\t9\tsend\tSend OBC.PING\t\n\
                    script\tb.star\t\tb.star:3 what is this\ntest\ttest_c\t\nafter\nnonsense\n";
        let catalog = Catalog::read(text);
        assert_eq!(catalog.tests().map(Test::title).collect::<Vec<_>>(), ["EPS-1: it works", "test_b"]);
        assert!(catalog.tests().all(|t| t.is_critical && t.file == "a.star" && t.after.len() == 1));
        let first = catalog.tests().next().unwrap();
        assert_eq!((first.steps[0].depth, first.steps[0].note.as_str()), (1, "must fail"));
        assert_eq!(first.lines, [(3, "def test_a():".to_string()), (4, "    x".to_string())]);
        assert_eq!(catalog.scripts[0].about, "First");
        assert_eq!(catalog.broken, [("b.star".to_string(), "b.star:3 what is this".to_string())]);
    }
}
