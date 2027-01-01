//! Everything around the pages: sidebar, top bar, search and dialogs.

mod control;
mod link_state;
mod palette;
mod scroll_buttons;
mod settings_dialog;
mod sidebar;
mod sign_in;
mod toasts;
mod top_bar;

pub use control::{ControlBar, ControlMenu};
pub use link_state::{LinkBanner, LinkMenu};
pub use palette::Palette;
pub use scroll_buttons::ScrollButtons;
pub use settings_dialog::SettingsDialog;
pub use sidebar::Sidebar;
pub use sign_in::SignIn;
pub use toasts::Toasts;
pub use top_bar::TopBar;

/// Name of the app. The first ground segment was whoever heard the beeps of
/// Sputnik 1. The first packet of a spacecraft is its first beep.
pub const APP_NAME: &str = "FirstBeep";

/// A page in the main menu.
#[derive(Clone, Copy)]
pub struct Page {
    pub address: &'static str,
    pub title: &'static str,
    pub symbol: &'static str,
}

const fn page(address: &'static str, title: &'static str, symbol: &'static str) -> Page {
    Page { address, title, symbol }
}

/// The first five are also in the bar at the foot of narrow screens.
pub const PAGES: [Page; 11] = [
    page("/", "Bench", "bench"),
    page("/telemetry", "Telemetry", "telemetry"),
    page("/compare", "Compare", "compare"),
    page("/commands", "Commands", "commands"),
    page("/events", "Events", "events"),
    page("/runsheets", "Runsheets", "queue"),
    page("/packets", "Packets", "packets"),
    page("/traffic", "Traffic", "traffic"),
    page("/tests", "Tests", "tests"),
    page("/interfaces", "Interfaces", "plug"),
    page("/recordings", "Recordings", "clock"),
];
