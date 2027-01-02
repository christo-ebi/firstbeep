//! What the Bench page shows, and in what order. The page itself writes it into a
//! file of its own, `bench.kdl`, next to the mission file.
//!
//! It only chooses what is on that page. Everything is still received, checked
//! against its limits and recorded.
//!
//! - `kind`: the kinds of cards, and what each needs
//! - `card`: one card with its settings
//! - `file`: reads and writes `bench.kdl`

mod card;
mod file;
mod kind;

pub use card::{Card, MOST_MINUTES};
pub use kind::{Fits, Kind, Size};

use super::{Param, Subsystem};

/// More cards on one page would help nobody, and slow down small computers.
pub const MOST_CARDS: usize = 60;

#[derive(Clone, PartialEq, Debug, Default)]
pub struct Layout {
    /// On the card with the coloured tiles: subsystems in the order in which they
    /// are shown, each with its parameters.
    pub tiles: Vec<(Subsystem, Vec<Param>)>,
    pub cards: Vec<Card>,
}

impl Layout {
    /// What the page shows unless someone chose.
    pub fn everything() -> Layout {
        Layout { tiles: Layout::all_tiles(), cards: Layout::usual_cards() }
    }

    pub fn all_tiles() -> Vec<(Subsystem, Vec<Param>)> {
        Subsystem::all().map(|subsystem| (subsystem, subsystem.params().collect())).collect()
    }

    /// The tiles, and below them a card for each subsystem.
    pub fn usual_cards() -> Vec<Card> {
        std::iter::once(Card::tiles()).chain(Subsystem::all().map(Card::of_subsystem)).collect()
    }

    /// Parameters that have a tile.
    pub fn params(&self) -> impl Iterator<Item = Param> {
        self.tiles.iter().flat_map(|(_, params)| params.iter().copied())
    }

    /// Tiles of a subsystem.
    pub fn of(&self, subsystem: Subsystem) -> &[Param] {
        self.tiles.iter().find(|(shown, _)| *shown == subsystem).map_or(&[], |(_, params)| params)
    }

    pub fn has_tiles(&self) -> bool {
        self.cards.iter().any(|card| card.kind == Kind::Tiles)
    }
}
