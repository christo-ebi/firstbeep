//! What a chart can show beyond the usual, all behind one button:
//!
//! - `menu`: the button, and the list of what can be switched on
//! - `layers`: drawn on the chart itself: the earlier line, low and high, a limit
//!   that is being tried
//! - `measure`: two marks, and what happened between them
//! - `trial`: how often another limit would have warned
//! - `frequency`: the rhythms in a value
//! - `overview`, `switches`: strips below the chart

mod frequency;
mod layers;
mod measure;
mod menu;
mod overview;
mod panel;
mod switches;
mod trial;

pub use frequency::Frequency;
pub use measure::Measured;
pub use menu::MoreMenu;
pub use overview::Overview;
pub use switches::Switches;
pub use trial::{Trial, TrialPanel};

/// What the mouse or the place of the chart is used for now. Not remembered.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum Tool {
    #[default]
    None,
    /// Dragging measures instead of zooming.
    Measure,
    /// Another limit is tried.
    Trial,
    /// Rhythms instead of time.
    Frequency,
}
