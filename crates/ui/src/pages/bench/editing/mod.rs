//! Choosing and arranging the cards. Nothing is kept until it is saved.
//!
//! - `tools`: on each card: move, size, settings, remove
//! - `bar`: below the cards: save, cancel, reset
//! - `dialog`: adds a card, or changes one
//! - `drag`: moves things with the mouse or a finger
//! - `settings`: what a card is about
//! - `tiles`: the parameters on the card with the coloured tiles

mod bar;
mod dialog;
mod drag;
mod settings;
mod tiles;
mod tools;

use firstbeep_core::mission::{Card, Kind, Layout, MOST_CARDS, Size};
use leptos::prelude::*;

use super::grid::{Item, Tiles};
pub use bar::EditBar;
pub use dialog::Editor;
pub use drag::is_on_control;
use drag::{Drag, attribute};
pub use tools::CardTools;

/// What is open above the page.
#[derive(Clone, Copy, PartialEq)]
enum Open {
    Nothing,
    /// A new card is chosen.
    Add,
    /// The settings of a card.
    Card(u32),
    Tiles,
}

/// The page while it is being arranged. There is one, which lives as long as the page.
#[derive(Clone, Copy)]
pub struct Draft {
    /// Whether the page is being arranged now.
    pub is_on: RwSignal<bool>,
    pub items: RwSignal<Vec<Item>>,
    pub tiles: RwSignal<Tiles>,
    pub drag: Drag<u32>,
    open: RwSignal<Open>,
    /// Number for the next new card.
    next: StoredValue<u32>,
}

impl Draft {
    pub fn new() -> Draft {
        let items = RwSignal::new(vec![]);
        let find = |element: &web_sys::Element| attribute(element, "data-card")?.parse().ok();
        Draft {
            is_on: RwSignal::new(false),
            items,
            tiles: RwSignal::new(vec![]),
            drag: Drag::new(find, "", move |moved, to| items.update(|items| swap_in(items, moved, to))),
            open: RwSignal::new(Open::Nothing),
            next: StoredValue::new(0),
        }
    }

    /// Begins with what is shown now.
    pub fn begin(self, layout: &Layout) {
        self.items.set(Item::numbered(&layout.cards));
        self.tiles.set(layout.tiles.clone());
        self.next.set_value(layout.cards.len() as u32);
        self.open.set(Open::Nothing);
        self.is_on.set(true);
    }

    fn layout(self) -> Layout {
        let cards = self.items.with(|items| items.iter().map(|item| item.card.clone()).collect());
        Layout { tiles: self.tiles.get(), cards }
    }

    fn reset(self) {
        let usual = Layout::everything();
        self.tiles.set(usual.tiles);
        self.items.set(vec![]);
        usual.cards.into_iter().for_each(|card| self.insert(card));
    }

    pub fn is_full(self) -> bool {
        self.items.with(|items| items.len() >= MOST_CARDS)
    }

    fn has(self, kind: Kind) -> bool {
        self.items.with(|items| items.iter().any(|item| item.card.kind == kind))
    }

    pub fn add(self) {
        self.open.set(Open::Add);
    }

    fn insert(self, card: Card) {
        let id = self.next.get_value();
        self.next.set_value(id + 1);
        self.items.update(|items| items.push(Item { id, card }));
    }

    fn change(self, id: u32, change: impl Fn(&mut Card)) {
        self.items.update(|items| {
            items.iter_mut().filter(|item| item.id == id).for_each(|item| change(&mut item.card));
        });
    }

    fn resize(self, id: u32, size: Size) {
        self.change(id, |card| card.size = size);
    }

    fn remove(self, id: u32) {
        self.items.update(|items| items.retain(|item| item.id != id));
    }

    /// Moves a card by some places.
    fn step(self, id: u32, by: isize) {
        self.items.update(|items| {
            let place = items.iter().position(|item| item.id == id);
            if let Some(target) = place.and_then(|place| place.checked_add_signed(by)) {
                move_to(items, |item| item.id == id, target);
            }
        });
    }
}

/// Puts a card where another one is.
fn swap_in(items: &mut Vec<Item>, moved: u32, to: u32) {
    if let Some(target) = items.iter().position(|item| item.id == to) {
        move_to(items, |item| item.id == moved, target);
    }
}

/// Moves an entry to the place of another, and those between make room.
fn move_to<T>(entries: &mut Vec<T>, is_it: impl Fn(&T) -> bool, target: usize) {
    if let Some(from) = entries.iter().position(is_it)
        && target < entries.len()
    {
        let entry = entries.remove(from);
        entries.insert(target, entry);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cards_are_added_moved_and_removed() {
        let draft = Draft::new();
        draft.begin(&Layout::everything());
        let ids = || draft.items.with_untracked(|items| items.iter().map(|item| item.id).collect::<Vec<_>>());
        draft.insert(Card::new(Kind::Trend).unwrap());
        assert_eq!(ids(), [0, 1, 2, 3, 4, 5, 6, 7]);
        draft.step(7, -1);
        draft.step(0, -1);
        draft.items.update(|items| swap_in(items, 1, 5));
        draft.remove(2);
        assert_eq!(ids(), [0, 3, 4, 5, 1, 7, 6]);
        draft.resize(7, Size::L);
        assert!(draft.layout().cards.iter().any(|card| card.kind == Kind::Trend && card.size == Size::L));
        // A number is never used twice, or a card could be taken for another.
        draft.reset();
        assert_eq!((draft.layout(), ids()[0]), (Layout::everything(), 8));
    }
}
