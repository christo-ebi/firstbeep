//! What a card on the Bench page shows.
//!
//! Each kind of card is one function in [`kinds`]. It takes the ground session and
//! the settings of the card, and returns a [`Face`]: texts, and a [`Drawing`] in
//! percent of its place. It knows nothing of a screen, so that all of it can be
//! tested directly, and the screens draw every kind in the same way.
//!
//! To add a kind: a line in `core/src/mission/layout/kind.rs`, a function here, and
//! its name and explanation in `ui/src/cards/catalog.rs`.
//!
//! - `face`: what a card consists of
//! - `drawing`: lines, areas, dots and labels
//! - `panels`: what can be shown below a chart
//! - `course`: values over time, in as many pieces as there is room for
//! - `numbers`: the statistics

mod course;
mod drawing;
mod face;
pub mod kinds;
pub mod numbers;
pub mod panels;
pub mod words;

pub use course::Window;
pub use drawing::{Drawing, Label, Place, Shape, Style, Tone};
pub use face::{Body, Face, Lane, Row};
pub use kinds::face;

use firstbeep_core::ground::Ground;
use firstbeep_core::mission::Param;

/// A small curve of the last minutes, without numbers.
pub fn spark(ground: &Ground, param: Param, minutes: u16) -> Option<Drawing> {
    const PIECES: usize = 60;
    let window = Window::last(&ground.history, minutes);
    let course = course::Course::of(&ground.history, param, window, PIECES);
    course.spark(Tone::of(ground.health.of(param)), course::least_range(param))
}
