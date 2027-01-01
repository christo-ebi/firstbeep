//! What the Bench page shows, and in what order: tiles for parameters, and below
//! them cards for subsystems. The page itself writes it into a file of its own,
//! `bench.kdl`, next to the mission file.
//!
//! It only chooses what is on that page. Everything is still received, checked
//! against its limits and recorded.

use kdl::KdlDocument;

use super::{Param, Subsystem};

const HEAD: &str = "\
// What the Bench page shows, and in what order. Written by the page itself, under
// \"Customize\". Without this file it shows everything.
";

/// Parameters of a subsystem that have a tile.
const SHOW: &str = "show";
/// A subsystem that has a card, and the parameter on it.
const CARD: &str = "card";
/// No subsystem has a card. Without any word about cards, all have one.
const NO_CARDS: &str = "no-cards";

/// The lines of the file, as words. None if it cannot be read.
fn lines(text: &str) -> Option<Vec<(String, Vec<String>)>> {
    let document = text.parse::<KdlDocument>().ok()?;
    let words =
        |node: &kdl::KdlNode| node.entries().iter().filter_map(|e| Some(e.value().as_string()?.into())).collect();
    Some(document.nodes().iter().map(|node| (node.name().value().to_string(), words(node))).collect())
}

fn param_of(subsystem: Subsystem, id: &str) -> Option<Param> {
    subsystem.params().find(|param| param.id == id)
}

#[derive(Clone, PartialEq, Debug, Default)]
pub struct Layout {
    /// Subsystems in the order in which they are shown, each with its parameters.
    pub tiles: Vec<(Subsystem, Vec<Param>)>,
    /// One for a subsystem, with the parameter that is on it.
    pub cards: Vec<Param>,
}

impl Layout {
    /// What the page shows unless someone chose.
    pub fn everything() -> Layout {
        Layout { tiles: Layout::all_tiles(), cards: Layout::all_cards() }
    }

    fn all_tiles() -> Vec<(Subsystem, Vec<Param>)> {
        Subsystem::all().map(|subsystem| (subsystem, subsystem.params().collect())).collect()
    }

    pub fn all_cards() -> Vec<Param> {
        Subsystem::all().map(|subsystem| subsystem.hero).collect()
    }

    /// Reads `bench.kdl`. What this mission does not have, or what comes twice, is
    /// left out. Where nothing remains, everything is shown: how a page looks must
    /// not keep anyone from working.
    pub fn read(text: &str) -> Layout {
        let mut layout = Layout::default();
        let mut has_cards = true;
        for (kind, words) in lines(text).unwrap_or_default() {
            let (key, ids) = words.split_first().map_or(("", &[][..]), |(key, ids)| (key.as_str(), ids));
            match (kind.as_str(), Subsystem::by_key(key)) {
                (SHOW, Some(subsystem)) => layout.add_tiles(subsystem, ids),
                (CARD, Some(subsystem)) => layout.add_card(subsystem, ids),
                (NO_CARDS, _) => has_cards = false,
                _ => {}
            }
        }
        if layout.tiles.is_empty() {
            layout.tiles = Layout::all_tiles();
        }
        match has_cards {
            false => layout.cards.clear(),
            true if layout.cards.is_empty() => layout.cards = Layout::all_cards(),
            true => {}
        }
        layout
    }

    fn add_tiles(&mut self, subsystem: Subsystem, ids: &[String]) {
        let mut params: Vec<Param> = vec![];
        for param in ids.iter().filter_map(|id| param_of(subsystem, id)) {
            if !params.contains(&param) {
                params.push(param);
            }
        }
        if !params.is_empty() && self.of(subsystem).is_empty() {
            self.tiles.push((subsystem, params));
        }
    }

    /// Without a parameter that exists, the card has the leading one.
    fn add_card(&mut self, subsystem: Subsystem, ids: &[String]) {
        if self.cards.iter().all(|param| param.app.subsystem != subsystem) {
            self.cards.push(ids.first().and_then(|id| param_of(subsystem, id)).unwrap_or(subsystem.hero));
        }
    }

    /// What is wrong with the file, in words. Each is left out when it is used.
    pub fn problems(text: &str) -> Vec<String> {
        let Some(lines) = lines(text) else {
            return vec!["This cannot be read, so everything is shown".into()];
        };
        let mut problems = vec![];
        for (kind, words) in lines {
            if kind == NO_CARDS {
                continue;
            }
            if ![SHOW, CARD].contains(&kind.as_str()) {
                problems.push(format!("\"{kind}\" is not known here. Possible: {SHOW}, {CARD}, {NO_CARDS}"));
                continue;
            }
            let Some((key, ids)) = words.split_first() else { continue };
            let Some(subsystem) = Subsystem::by_key(key) else {
                problems.push(format!("There is no subsystem \"{key}\""));
                continue;
            };
            let unknown = ids.iter().filter(|id| param_of(subsystem, id).is_none());
            problems.extend(unknown.map(|id| format!("{key} has no parameter \"{id}\"")));
        }
        problems
    }

    /// The contents of `bench.kdl`, empty if everything is shown. Tiles or cards that
    /// nobody changed are not in it: what is added to the mission later is then
    /// shown too.
    pub fn to_file(&self) -> String {
        let mut lines = String::new();
        if self.tiles != Layout::all_tiles() {
            for (subsystem, params) in &self.tiles {
                let ids: String = params.iter().map(|param| format!(" \"{}\"", param.id)).collect();
                lines += &format!("{SHOW} \"{}\"{ids}\n", subsystem.key);
            }
        }
        if self.cards.is_empty() {
            lines += &format!("{NO_CARDS}\n");
        } else if self.cards != Layout::all_cards() {
            for param in &self.cards {
                lines += &format!("{CARD} \"{}\" \"{}\"\n", param.app.subsystem.key, param.id);
            }
        }
        if lines.is_empty() { lines } else { format!("{HEAD}{lines}") }
    }

    /// Those that have a tile.
    pub fn params(&self) -> impl Iterator<Item = Param> {
        self.tiles.iter().flat_map(|(_, params)| params.iter().copied())
    }

    /// Tiles of a subsystem.
    pub fn of(&self, subsystem: Subsystem) -> &[Param] {
        self.tiles.iter().find(|(shown, _)| *shown == subsystem).map_or(&[], |(_, params)| params)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mission::demo::{params, subsystems};

    fn some() -> Layout {
        Layout {
            tiles: vec![(subsystems::OBC, vec![params::MODE]), (subsystems::EPS, vec![params::BUS_I, params::BUS_V])],
            cards: vec![params::MODE, params::BUS_V],
        }
    }

    #[test]
    fn a_choice_is_written_and_read_again() {
        let file = some().to_file();
        let lines =
            "show \"OBC\" \"MODE\"\nshow \"EPS\" \"BUS_I\" \"BUS_V\"\ncard \"OBC\" \"MODE\"\ncard \"EPS\" \"BUS_V\"\n";
        assert!(file.ends_with(lines), "{file}");
        assert_eq!((Layout::read(&file), Layout::problems(&file)), (some(), vec![]));
        assert_eq!(Layout::everything().to_file(), "");
        assert_eq!(Layout::read(""), Layout::everything());
    }

    #[test]
    fn tiles_and_cards_are_chosen_apart() {
        // A file from before there were cards to choose.
        let tiles = Layout::read("show \"EPS\" \"BUS_V\"");
        assert_eq!((tiles.params().count(), tiles.cards.clone()), (1, Layout::all_cards()));
        assert!(!tiles.to_file().contains(CARD));
        let cards = Layout { cards: vec![], ..Layout::everything() };
        assert!(cards.to_file().ends_with("no-cards\n") && !cards.to_file().contains("show \""));
        assert_eq!((Layout::read(&cards.to_file()), Layout::problems(&cards.to_file())), (cards, vec![]));
    }

    #[test]
    fn what_makes_no_sense_is_left_out_and_named() {
        let odd = r#"
            show "OBC" "MODE" "MODE" "NOTHING"
            show "XYZ" "A"
            show
            show "EPS" "BUS_I" "BUS_V"
            show "OBC" "CPU"
            show "THM"
            card "OBC" "MODE"
            card "EPS" "BUS_V"
            card "EPS" "BUS_I"
            card
        "#;
        assert_eq!(Layout::read(odd), some());
        assert_eq!(Layout::read("card \"EPS\" \"OLD\"").cards, [subsystems::EPS.hero]);
        for unreadable in ["show \"", "show \"XYZ\" \"A\"", "card \"XYZ\"", "subsystem {"] {
            assert_eq!(Layout::read(unreadable), Layout::everything(), "{unreadable}");
        }
        let problems = Layout::problems("show \"EPS\" \"OLD\" \"BUS_V\"\ncard \"XYZ\"\nEPS");
        assert_eq!(problems[..2], ["EPS has no parameter \"OLD\"", "There is no subsystem \"XYZ\""]);
        assert!(problems[2].contains("\"EPS\" is not known here"));
        assert_eq!(Layout::problems("show \"").len(), 1);
    }
}
