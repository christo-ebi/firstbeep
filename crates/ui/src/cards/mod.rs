//! Cards on the Bench page. What each shows is worked out in the crate `cards`.
//! Here it is put on the screen, in the same way for all of them.
//!
//! - `catalog`: names, and how each kind is read
//! - `view`: a card
//! - `drawing`: lines, areas and labels

pub mod catalog;
mod drawing;
mod view;

pub use drawing::drawing;
pub use view::{CardFace, CardHelp};
