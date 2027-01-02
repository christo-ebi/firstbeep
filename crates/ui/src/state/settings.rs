use firstbeep_core::ground::EventKind;
use firstbeep_core::proto::Severity;
use leptos::prelude::*;

use super::extras::Extras;
use super::shared::renew_listeners;

use super::storage::{load, load_value, save};
use crate::browser;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Theme {
    Light,
    Dark,
    /// Follows the device.
    System,
}

impl Theme {
    fn key(self) -> &'static str {
        match self {
            Theme::Light => "light",
            Theme::Dark => "dark",
            Theme::System => "system",
        }
    }
}

/// Interface scale steps, in percent.
pub const SCALES: [u32; 9] = [75, 90, 100, 110, 125, 150, 175, 200, 250];
/// Text size steps, in percent. They change text without changing the layout.
pub const TEXT_SIZES: [(u32, &str); 4] = [(90, "Small"), (100, "Default"), (115, "Large"), (130, "Largest")];
/// Below this width, in units of the text size, there is one column.
const NARROW: f64 = 47.5;

/// What charts mark: one bit per kind of event, and the two named below.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Marks(u16);

impl Marks {
    /// Severities of subsystems' events use the first four bits.
    const SUBSYSTEMS: u16 = 0b1111;
    pub const COMMANDS: Marks = Marks(1 << 4);
    /// Events of every subsystem, not only of those on the chart.
    pub const EVERY_SUBSYSTEM: Marks = Marks(1 << 5);
    /// The ground's checks follow, in the same order of severity.
    const GROUND_AT: u16 = 6;

    pub fn of(kind: EventKind) -> Marks {
        let bit = 1 << kind.level as u16;
        Marks(if kind.from_ground { bit << Marks::GROUND_AT } else { bit })
    }

    fn usual() -> Marks {
        let serious = 1 << Severity::High as u16 | 1 << Severity::Medium as u16;
        Marks(serious | serious << Marks::GROUND_AT | Marks::COMMANDS.0)
    }

    /// A choice saved before the ground's checks could be chosen apart. They
    /// were shown together with the events, and still are.
    fn from_shared(bits: u16) -> Marks {
        // The ground makes no checks of low severity.
        let checks = bits & Marks::SUBSYSTEMS & !(1 << Severity::Low as u16);
        Marks(bits | checks << Marks::GROUND_AT)
    }

    fn saved() -> Option<Marks> {
        let shared = || load_value("marks", |_| true).map(Marks::from_shared);
        load_value("chart-marks", |_| true).map(Marks).or_else(shared)
    }

    pub fn shows(self, what: Marks) -> bool {
        self.0 & what.0 != 0
    }

    pub fn toggle(&mut self, what: Marks) {
        self.0 ^= what.0;
    }

    pub fn show(&mut self, what: Marks) {
        self.0 |= what.0;
    }

    pub fn hide_events(&mut self) {
        self.0 &= !(Marks::SUBSYSTEMS | Marks::SUBSYSTEMS << Marks::GROUND_AT);
    }

    pub fn shows_events(self) -> bool {
        self.0 & (Marks::SUBSYSTEMS | Marks::SUBSYSTEMS << Marks::GROUND_AT) != 0
    }
}

/// How the app looks. Saved in the browser.
#[derive(Clone, Copy)]
pub struct Settings {
    pub theme: RwSignal<Theme>,
    device_is_dark: RwSignal<bool>,
    pub scale: RwSignal<u32>,
    pub text_size: RwSignal<u32>,
    /// Room for only one column, after scaling.
    pub is_narrow: RwSignal<bool>,
    /// The sidebar stays open. Otherwise it opens while pointed at.
    pub keeps_sidebar: RwSignal<bool>,
    /// The command box stays open. Otherwise it is a small button until used.
    pub keeps_box: RwSignal<bool>,
    pub marks: RwSignal<Marks>,
    /// What charts show beyond the usual.
    pub extras: RwSignal<Extras>,
}

const DARK_QUERY: &str = "(prefers-color-scheme: dark)";

impl Settings {
    pub(super) fn renew_listeners(self) {
        renew_listeners(self.theme);
        renew_listeners(self.device_is_dark);
        renew_listeners(self.scale);
        renew_listeners(self.text_size);
        renew_listeners(self.is_narrow);
        renew_listeners(self.keeps_sidebar);
        renew_listeners(self.keeps_box);
        renew_listeners(self.marks);
        renew_listeners(self.extras);
    }

    pub(super) fn load() -> Settings {
        let theme = match load("theme").as_deref() {
            Some("light") => Theme::Light,
            Some("dark") => Theme::Dark,
            _ => Theme::System,
        };
        let is_text_size = |size: &u32| TEXT_SIZES.iter().any(|(s, _)| s == size);
        let settings = Settings {
            theme: RwSignal::new(theme),
            device_is_dark: RwSignal::new(browser::media_matches(DARK_QUERY).unwrap_or(true)),
            scale: RwSignal::new(load_value("scale", |s| SCALES.contains(s)).unwrap_or(100)),
            text_size: RwSignal::new(load_value("text", is_text_size).unwrap_or(100)),
            is_narrow: RwSignal::new(false),
            keeps_sidebar: RwSignal::new(load("sidebar.mode").as_deref() == Some("open")),
            keeps_box: RwSignal::new(load("command-box").as_deref() != Some("small")),
            marks: RwSignal::new(Marks::saved().unwrap_or(Marks::usual())),
            extras: RwSignal::new(Extras::saved()),
        };
        settings.apply();
        settings
    }

    /// Keeps the page and the saved values in step with the settings.
    fn apply(self) {
        Effect::new(move |_| {
            browser::set_root_attribute("data-theme", if self.is_dark() { "dark" } else { "light" });
            save("theme", self.theme.get().key());
        });
        Effect::new(move |_| {
            let (scale, text) = (self.scale.get(), self.text_size.get());
            let style = format!("font-size:{}px;--fs:{}", 0.16 * f64::from(scale), f64::from(text) / 100.0);
            browser::set_root_attribute("style", &style);
            browser::set_root_attribute("data-text", if text > 100 { "large" } else { "normal" });
            save("scale", &scale.to_string());
            save("text", &text.to_string());
            self.measure();
        });
        Effect::new(move |_| save("sidebar.mode", if self.keeps_sidebar.get() { "open" } else { "auto" }));
        Effect::new(move |_| save("command-box", if self.keeps_box.get() { "open" } else { "small" }));
        Effect::new(move |_| save("chart-extras", &self.extras.get().to_text()));
        Effect::new(move |_| save("chart-marks", &self.marks.get().0.to_string()));
        let resize = window_event_listener(leptos::ev::resize, move |_| self.measure());
        on_cleanup(move || resize.remove());
    }

    /// Chooses the layout from the space left after scaling, so that a small
    /// window and a large scale behave the same.
    fn measure(self) {
        let text = f64::from(self.text_size.get_untracked()) / 100.0;
        let unit = 0.16 * f64::from(self.scale.get_untracked()) * text.max(1.0);
        let is_narrow = browser::window_size().0 / unit < NARROW;
        self.is_narrow.set(is_narrow);
        browser::set_root_attribute("data-narrow", if is_narrow { "true" } else { "false" });
    }

    pub(super) fn check_device_theme(self) {
        if let Some(is_dark) = browser::media_matches(DARK_QUERY)
            && is_dark != self.device_is_dark.get_untracked()
        {
            self.device_is_dark.set(is_dark);
        }
    }

    pub fn is_dark(self) -> bool {
        match self.theme.get() {
            Theme::Light => false,
            Theme::Dark => true,
            Theme::System => self.device_is_dark.get(),
        }
    }

    /// Everything that changes how a canvas has to be drawn.
    pub fn look(self) -> (bool, u32, u32) {
        (self.is_dark(), self.scale.get(), self.text_size.get())
    }

    /// Goes to the next larger or smaller scale.
    pub fn step_scale(self, larger: bool) {
        self.scale.update(|scale| {
            let next =
                if larger { SCALES.iter().find(|s| **s > *scale) } else { SCALES.iter().rev().find(|s| **s < *scale) };
            *scale = next.copied().unwrap_or(*scale);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_older_choice_of_marks_keeps_showing_the_ground_checks() {
        let marks = Marks::from_shared(1 << Severity::High as u16 | Marks::COMMANDS.0);
        for from_ground in [false, true] {
            assert!(marks.shows(Marks::of(EventKind { level: Severity::High, from_ground })));
            assert!(!marks.shows(Marks::of(EventKind { level: Severity::Medium, from_ground })));
        }
        assert!(marks.shows(Marks::COMMANDS) && !marks.shows(Marks::EVERY_SUBSYSTEM));
    }

    #[test]
    fn every_mark_has_a_bit_of_its_own() {
        let kinds = EventKind::from_subsystems().into_iter().chain(EventKind::ground_checks());
        let marks: Vec<Marks> = kinds.map(Marks::of).chain([Marks::COMMANDS, Marks::EVERY_SUBSYSTEM]).collect();
        let sum = marks.iter().fold(0, |sum, mark| sum | mark.0);
        assert_eq!(sum.count_ones() as usize, marks.len());
    }
}
