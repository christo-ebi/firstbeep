//! Which parameters the Bench page shows, and in what order. The page itself writes
//! it into a file of its own, `bench.kdl`, next to the mission file.
//!
//! It only chooses what is on that page. Everything is still received, checked
//! against its limits and recorded.

use kdl::KdlDocument;

use super::{Param, Unit};

const HEAD: &str = "\
// What the Bench page shows, and in what order. Written by the page itself, under
// \"Customize\". Without this file it shows everything.
";

/// The words of each line that shows something.
fn shown(text: &str) -> Vec<Vec<String>> {
    let Ok(document) = text.parse::<KdlDocument>() else { return vec![] };
    let lines = document.nodes().iter().filter(|node| node.name().value() == "show");
    let words =
        |node: &kdl::KdlNode| node.entries().iter().filter_map(|e| Some(e.value().as_string()?.into())).collect();
    lines.map(words).collect()
}

/// Units in the order in which they are shown, each with its parameters.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Layout(pub Vec<(Unit, Vec<Param>)>);

impl Layout {
    /// What the page shows unless someone chose.
    pub fn everything() -> Layout {
        Layout(Unit::all().map(|unit| (unit, unit.params().collect())).collect())
    }

    /// Reads `bench.kdl`. A file that cannot be read, or is empty, shows
    /// everything: how a page looks must not keep anyone from working.
    pub fn of_file(text: &str) -> Layout {
        let lines: Vec<String> = shown(text).iter().map(|words| words.join(" ")).collect();
        let layout = Layout::read(&lines.join("\n"));
        if layout.0.is_empty() { Layout::everything() } else { layout }
    }

    /// What is wrong with the file, in words. Each is left out when it is used.
    pub fn problems(text: &str) -> Vec<String> {
        if text.parse::<KdlDocument>().is_err() {
            return vec!["This cannot be read, so everything is shown".into()];
        }
        let mut problems = vec![];
        for words in shown(text) {
            let Some((key, ids)) = words.split_first() else { continue };
            let Some(unit) = Unit::by_key(key) else {
                problems.push(format!("There is no unit \"{key}\""));
                continue;
            };
            let unknown = ids.iter().filter(|id| unit.params().all(|param| param.id != *id));
            problems.extend(unknown.map(|id| format!("{key} has no parameter \"{id}\"")));
        }
        problems
    }

    /// The contents of `bench.kdl`. None if everything is shown: without the file,
    /// parameters that are added to the mission later are shown too.
    pub fn to_file(&self) -> Option<String> {
        let line = |(unit, params): &(Unit, Vec<Param>)| {
            let ids: String = params.iter().map(|param| format!(" \"{}\"", param.id)).collect();
            format!("show \"{}\"{ids}\n", unit.key)
        };
        let lines: String = self.0.iter().map(line).collect();
        (*self != Layout::everything()).then(|| format!("{HEAD}{lines}"))
    }

    pub fn params(&self) -> impl Iterator<Item = Param> {
        self.0.iter().flat_map(|(_, params)| params.iter().copied())
    }

    pub fn of(&self, unit: Unit) -> &[Param] {
        self.0.iter().find(|(shown, _)| *shown == unit).map_or(&[], |(_, params)| params)
    }

    /// Reads what [`Layout::to_text`] wrote. What this mission does not have, or
    /// what comes twice, is left out.
    pub fn read(text: &str) -> Layout {
        let mut layout = Layout::default();
        for line in text.lines() {
            let mut words = line.split_whitespace();
            let Some(unit) = words.next().and_then(Unit::by_key) else { continue };
            let mut params: Vec<Param> = vec![];
            for param in words.filter_map(|id| unit.params().find(|param| param.id == id)) {
                if !params.contains(&param) {
                    params.push(param);
                }
            }
            if !params.is_empty() && layout.of(unit).is_empty() {
                layout.0.push((unit, params));
            }
        }
        layout
    }

    /// A line for each unit: its key and those of its parameters.
    pub fn to_text(&self) -> String {
        let line = |(unit, params): &(Unit, Vec<Param>)| {
            let ids: String = params.iter().map(|param| format!(" {}", param.id)).collect();
            format!("{}{ids}\n", unit.key)
        };
        self.0.iter().map(line).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mission::demo::{params, units};

    fn some() -> Layout {
        Layout(vec![(units::OBC, vec![params::MODE]), (units::EPS, vec![params::BUS_I, params::BUS_V])])
    }

    #[test]
    fn a_choice_is_written_and_read_again() {
        let file = some().to_file().unwrap();
        assert!(file.ends_with("show \"OBC\" \"MODE\"\nshow \"EPS\" \"BUS_I\" \"BUS_V\"\n"), "{file}");
        assert_eq!((Layout::of_file(&file), Layout::problems(&file)), (some(), vec![]));
        assert_eq!(Layout::read(&some().to_text()), some());
        assert_eq!(Layout::everything().to_file(), None);
    }

    #[test]
    fn what_makes_no_sense_is_left_out_and_named() {
        let odd = "OBC MODE MODE NOTHING\nXYZ A\n\nEPS BUS_I BUS_V\nOBC CPU\nTHM\n\" }";
        assert_eq!(Layout::read(odd), some());
        for unreadable in ["show \"", "", "show \"XYZ\" \"A\"", "unit {"] {
            assert_eq!(Layout::of_file(unreadable), Layout::everything(), "{unreadable}");
        }
        let problems = Layout::problems("show \"EPS\" \"OLD\" \"BUS_V\"\nshow \"XYZ\"\n");
        assert_eq!(problems, ["EPS has no parameter \"OLD\"", "There is no unit \"XYZ\""]);
        assert_eq!(Layout::problems("show \"").len(), 1);
    }
}
