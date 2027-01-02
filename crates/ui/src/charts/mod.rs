//! Charts of parameters over time.
//!
//! [`ChartCard`] is the whole card: heading, toolbar, charts and numbers.
//! `TimeChart` is one chart. It draws on a canvas in these layers:
//!
//! - `lines`: the values, coloured by their limits
//! - `axes`: grid, times, numbers and limit lines
//! - `packet_bars`: received, damaged and missing packets at the foot
//! - `markers`: events, commands and notes
//!
//! What is not shown by itself is in `extras`, behind one button.

mod animation;
mod axes;
mod card;
mod extras;
mod go_to_time;
mod headline;
mod lines;
mod markers;
mod marks_menu;
mod numbers;
mod packet_bars;
mod picker;
mod plot;
mod pointer;
mod scale;
mod smooth;
mod table;
mod theme;
mod time_chart;
mod toolbar;
mod tooltip;
mod view;
mod window;

pub use card::ChartCard;
pub use go_to_time::GoToTime;
pub use picker::ComparePicker;

use firstbeep_core::ground::{Event, EventKind};
use firstbeep_core::mission::Subsystem;

use crate::browser;
use crate::state::Marks;

/// Newest edge of a live chart. Slightly behind real time, so that each new
/// sample slides in rather than popping up.
fn live_edge() -> f64 {
    browser::now() - 1.0
}

/// Whether an event is marked on a chart of these subsystems.
fn is_marked(event: &Event, marks: Marks, subsystems: &[Subsystem]) -> bool {
    marks.shows(Marks::of(EventKind::of(event)))
        && (marks.shows(Marks::EVERY_SUBSYSTEM) || event.app.is_some_and(|a| subsystems.contains(&a.subsystem)))
}
