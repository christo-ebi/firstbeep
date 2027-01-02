//! Reads and writes `bench.kdl`.

use kdl::{KdlDocument, KdlNode};

use super::{Card, Kind, Layout, MOST_CARDS, Size};
use crate::mission::file::check_depth;
use crate::mission::{Command, Param, Subsystem};

const HEAD: &str = "\
// What the Bench page shows, and in what order. Written by the page itself, under
// \"Customize\". Without this file it shows everything.
";

/// Parameters of a subsystem that have a tile.
const SHOW: &str = "show";
const CARD: &str = "card";
/// Written until 2027: only the tiles, and no card for a subsystem.
const NO_CARDS: &str = "no-cards";
const PROPERTIES: [&str; 4] = ["kind", "size", "minutes", "command"];

/// None for what cannot be read, or is nested so deeply that reading it would be risky.
fn parsed(text: &str) -> Option<KdlDocument> {
    check_depth(text).ok()?;
    text.parse().ok()
}

fn words(node: &KdlNode) -> Vec<&str> {
    node.entries().iter().filter(|e| e.name().is_none()).filter_map(|e| e.value().as_string()).collect()
}

fn text<'a>(node: &'a KdlNode, name: &str) -> Option<&'a str> {
    node.get(name)?.as_string()
}

fn param_of(subsystem: Subsystem, id: &str) -> Option<Param> {
    subsystem.params().find(|param| param.id == id)
}

/// A card with its settings. Without a kind it is one of the first version: a
/// subsystem, and the value on its card.
fn read_card(node: &KdlNode) -> Option<Card> {
    let words = words(node);
    let Some(kind) = text(node, "kind") else {
        let subsystem = Subsystem::by_key(words.first()?)?;
        let param = words.get(1).and_then(|id| param_of(subsystem, id)).unwrap_or(subsystem.hero);
        return Some(Card { params: vec![param], ..Card::of_subsystem(subsystem) });
    };
    let usual = Card::new(Kind::from_key(kind)?)?;
    let minutes = node.get("minutes").and_then(|v| u16::try_from(v.as_integer()?).ok());
    let card = Card {
        size: text(node, "size").and_then(Size::from_key).unwrap_or(usual.size),
        params: words.iter().filter_map(|path| Param::by_path(path)).collect(),
        minutes: minutes.unwrap_or(usual.minutes),
        command: text(node, "command").and_then(Command::by_path).or(usual.command),
        kind: usual.kind,
    };
    if words.is_empty() { card.completed() } else { card.written() }
}

fn write_card(card: &Card) -> String {
    let spec = card.kind.spec();
    let params: String = card.params.iter().map(|param| format!(" \"{}\"", param.path())).collect();
    let mut line = format!("{CARD}{params} kind=\"{}\" size=\"{}\"", spec.key, card.size.key());
    if spec.minutes.is_some() {
        line += &format!(" minutes={}", card.minutes);
    }
    if let Some(command) = card.command {
        line += &format!(" command=\"{}\"", command.path());
    }
    line + "\n"
}

impl Layout {
    /// Reads `bench.kdl`. What this mission does not have is left out. Where nothing
    /// remains, everything is shown: how a page looks must not keep anyone from
    /// working.
    pub fn read(text: &str) -> Layout {
        let document = parsed(text).unwrap_or_default();
        let mut layout = Layout::default();
        let mut is_old = false;
        for node in document.nodes() {
            match node.name().value() {
                SHOW => layout.add_tiles(&words(node)),
                CARD => {
                    is_old |= node.get("kind").is_none();
                    layout.cards.extend(read_card(node).filter(|_| layout.cards.len() < MOST_CARDS));
                }
                NO_CARDS => is_old = true,
                _ => {}
            }
        }
        if layout.tiles.is_empty() {
            layout.tiles = Layout::all_tiles();
        }
        if is_old && !layout.has_tiles() {
            // The tiles had a place of their own, above the cards.
            layout.cards.insert(0, Card::tiles());
        }
        if layout.cards.is_empty() {
            layout.cards = Layout::usual_cards();
        }
        layout
    }

    fn add_tiles(&mut self, words: &[&str]) {
        let Some((key, ids)) = words.split_first() else { return };
        let Some(subsystem) = Subsystem::by_key(key) else { return };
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

    /// The contents of `bench.kdl`, empty if everything is as usual. Tiles or cards
    /// that nobody changed are not in it: what is added to the mission later is then
    /// shown too.
    pub fn to_file(&self) -> String {
        let mut lines = String::new();
        if self.tiles != Layout::all_tiles() {
            for (subsystem, params) in &self.tiles {
                let ids: String = params.iter().map(|param| format!(" \"{}\"", param.id)).collect();
                lines += &format!("{SHOW} \"{}\"{ids}\n", subsystem.key);
            }
        }
        if self.cards != Layout::usual_cards() {
            lines.extend(self.cards.iter().map(write_card));
        }
        if lines.is_empty() { lines } else { format!("{HEAD}{lines}") }
    }

    /// What is wrong with the file, in words. Each is left out when it is used.
    pub fn problems(text: &str) -> Vec<String> {
        let Some(document) = parsed(text) else {
            return vec!["This cannot be read, so everything is shown".into()];
        };
        let cards = document.nodes().iter().filter(|node| node.name().value() == CARD).count();
        let too_many = (cards > MOST_CARDS).then(|| format!("Only the first {MOST_CARDS} of {cards} cards are shown"));
        document.nodes().iter().flat_map(problems_of).chain(too_many).collect()
    }
}

fn problems_of(node: &KdlNode) -> Vec<String> {
    let words = words(node);
    match node.name().value() {
        CARD if node.get("kind").is_some() => card_problems(node, &words),
        SHOW | CARD => {
            let Some((key, ids)) = words.split_first() else { return vec![] };
            let Some(subsystem) = Subsystem::by_key(key) else {
                return vec![format!("There is no subsystem \"{key}\"")];
            };
            let unknown = ids.iter().filter(|id| param_of(subsystem, id).is_none());
            unknown.map(|id| format!("{key} has no parameter \"{id}\"")).collect()
        }
        NO_CARDS => vec![],
        other => vec![format!("\"{other}\" is not known here. Possible: {SHOW}, {CARD}")],
    }
}

fn card_problems(node: &KdlNode, words: &[&str]) -> Vec<String> {
    let mut problems = vec![];
    let named = node.entries().iter().filter_map(|e| Some(e.name()?.value()));
    let most = text(node, "kind").and_then(Kind::from_key).map_or(usize::MAX, |kind| kind.spec().params.1);
    if words.len() > most && most > 0 {
        problems.push(format!("This kind of card has room for {most}, not {}", words.len()));
    }
    for name in named.filter(|name| !PROPERTIES.contains(name)) {
        problems.push(format!("A card has no \"{name}\". Possible: {}", PROPERTIES.join(", ")));
    }
    let Some(kind) = text(node, "kind").and_then(Kind::from_key) else {
        let keys: Vec<&str> = Kind::ALL.iter().map(|kind| kind.spec().key).collect();
        problems.push(format!("There is no such kind of card. Possible: {}", keys.join(", ")));
        return problems;
    };
    for path in words {
        match Param::by_path(path) {
            None => problems.push(format!("There is no parameter \"{path}\"")),
            Some(param) if !kind.spec().fits.takes(param) => {
                problems.push(format!("A card \"{}\" cannot show {path}", kind.spec().key));
            }
            Some(_) => {}
        }
    }
    if text(node, "size").is_some_and(|size| Size::from_key(size).is_none()) {
        problems.push("The size of a card is \"s\", \"m\" or \"l\"".into());
    }
    if let Some(path) = text(node, "command").filter(|path| Command::by_path(path).is_none()) {
        problems.push(format!("There is no command \"{path}\""));
    }
    problems
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mission::demo::{params, subsystems};

    fn some() -> Layout {
        let trend = Card { params: vec![params::BUS_V], minutes: 15, size: Size::L, ..Card::new(Kind::Trend).unwrap() };
        Layout {
            tiles: vec![(subsystems::OBC, vec![params::MODE]), (subsystems::EPS, vec![params::BUS_I, params::BUS_V])],
            cards: vec![trend, Card::tiles(), Card::new(Kind::Again).unwrap(), Card::new(Kind::Health).unwrap()],
        }
    }

    #[test]
    fn a_choice_is_written_and_read_again() {
        let file = some().to_file();
        assert!(file.contains("show \"OBC\" \"MODE\"\nshow \"EPS\" \"BUS_I\" \"BUS_V\"\n"), "{file}");
        assert!(file.contains("card \"EPS.BUS_V\" kind=\"trend\" size=\"l\" minutes=15\n"), "{file}");
        assert_eq!((Layout::read(&file), Layout::problems(&file)), (some(), vec![]));
        assert_eq!(Layout::everything().to_file(), "");
        assert_eq!(Layout::read(""), Layout::everything());
    }

    #[test]
    fn every_kind_has_a_first_form_that_survives_the_file() {
        for kind in Kind::ALL {
            let card = Card::new(*kind).unwrap_or_else(|| panic!("{kind:?}"));
            let layout = Layout { cards: vec![card], ..Layout::everything() };
            assert_eq!(Layout::read(&layout.to_file()), layout);
            assert_eq!(Layout::problems(&layout.to_file()), Vec::<String>::new());
        }
    }

    #[test]
    fn files_of_the_first_version_look_as_they_did() {
        let tiles = Layout::read("show \"EPS\" \"BUS_V\"");
        assert_eq!((tiles.params().count(), tiles.cards), (1, Layout::usual_cards()));
        let cards = Layout::read("card \"OBC\" \"MODE\"\ncard \"EPS\" \"OLD\"").cards;
        let shown: Vec<_> = cards.iter().map(|card| (card.kind, card.params.clone())).collect();
        let value = |param| (Kind::Value, vec![param]);
        assert_eq!(shown, [(Kind::Tiles, vec![]), value(params::MODE), value(subsystems::EPS.hero)]);
        assert_eq!(Layout::read("no-cards").cards, [Card::tiles()]);
    }

    #[test]
    fn what_makes_no_sense_is_left_out_and_named() {
        for unreadable in ["show \"", "show \"XYZ\" \"A\"", "card \"XYZ\" kind=\"odd\"", "subsystem {"] {
            assert_eq!(Layout::read(unreadable), Layout::everything(), "{unreadable}");
        }
        // A switch has no limits. The card stays about it, and says so.
        let odd = "card \"EPS.HEATER\" \"EPS.OLD\" kind=\"limits\" size=\"xl\" minutes=9999 colour=\"red\"";
        let card = Layout::read(odd).cards.remove(0);
        assert_eq!((card.params, card.minutes), (vec![params::HEATER], super::super::MOST_MINUTES));
        assert_eq!(Layout::read("card \"EPS.OLD\" kind=\"trend\"").cards[0].params, []);
        let pair = Layout::read("card \"EPS.BUS_V\" \"EPS.HEATER\" kind=\"pair\"").cards.remove(0);
        assert_eq!(pair.params, [params::BUS_V, params::HEATER]);
        let problems = Layout::problems(&format!("show \"EPS\" \"OLD\"\ncard \"XYZ\"\nEPS\n{odd}"));
        let named = [
            "no parameter \"OLD\"",
            "no subsystem \"XYZ\"",
            "\"EPS\" is not known",
            "has room for 1",
            "no \"colour\"",
            "cannot show EPS.HEATER",
            "no parameter \"EPS.OLD\"",
            "\"s\", \"m\" or \"l\"",
        ];
        assert_eq!(problems.len(), named.len(), "{problems:#?}");
        named.iter().zip(&problems).for_each(|(part, problem)| assert!(problem.contains(part), "{problem}"));
        let many = "card kind=\"health\"\n".repeat(200);
        assert_eq!(Layout::read(&many).cards.len(), MOST_CARDS);
        assert_eq!(Layout::problems(&many), ["Only the first 60 of 200 cards are shown"]);
    }
}
