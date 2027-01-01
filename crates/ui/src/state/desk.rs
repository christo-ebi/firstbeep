use firstbeep_core::mission::Param;
use firstbeep_core::run::Alert;
use leptos::prelude::*;

use super::shared::renew_listeners;

use super::storage::{load_lines, per_standard, save};

const MAX_RECENT: usize = 50;
const MAX_TOASTS: usize = 4;

/// The command box, and what the user set up with it.
#[derive(Clone, Copy)]
pub struct Desk {
    /// Text in the command box.
    pub draft: RwSignal<String>,
    /// Goes up to move the keyboard focus to the command box.
    pub focus_requests: RwSignal<u32>,
    /// Command whose progress is shown.
    pub last_sent: RwSignal<Option<u32>>,
    pub favourites: RwSignal<Vec<String>>,
    /// Earlier entries, oldest first.
    pub recent: RwSignal<Vec<String>>,
    pub alerts: RwSignal<Vec<Alert>>,
    pub toasts: RwSignal<Vec<Toast>>,
}

/// A raised alert that is still on screen.
#[derive(Clone, PartialEq)]
pub struct Toast {
    pub id: u32,
    /// Parameter to look at. None for a message that is no alert.
    pub param: Option<Param>,
    pub text: String,
}

impl Desk {
    pub(super) fn renew_listeners(self) {
        renew_listeners(self.draft);
        renew_listeners(self.focus_requests);
        renew_listeners(self.last_sent);
        renew_listeners(self.favourites);
        renew_listeners(self.recent);
        renew_listeners(self.alerts);
        renew_listeners(self.toasts);
    }

    pub(super) fn load() -> Desk {
        let desk = Desk {
            draft: RwSignal::new(String::new()),
            focus_requests: RwSignal::new(0),
            last_sent: RwSignal::new(None),
            favourites: RwSignal::new(load_lines(&per_standard("favs"))),
            recent: RwSignal::new(load_lines(&per_standard("recent"))),
            // They come from whoever watches them.
            alerts: RwSignal::new(vec![]),
            toasts: RwSignal::new(vec![]),
        };
        let (favourites, recent) = (per_standard("favs"), per_standard("recent"));
        Effect::new(move |_| save(&favourites, &desk.favourites.get().join("\n")));
        Effect::new(move |_| save(&recent, &desk.recent.get().join("\n")));
        desk
    }

    /// Puts text in the command box and moves the focus there.
    pub fn compose(self, text: String) {
        self.draft.set(text);
        self.ask_for_focus();
    }

    /// Opens the command box if it is small, and moves the focus there.
    pub fn ask_for_focus(self) {
        self.focus_requests.update(|n| *n = n.wrapping_add(1));
    }

    pub(super) fn remember(self, text: String) {
        self.recent.update(|recent| {
            recent.retain(|r| *r != text);
            recent.push(text);
            let extra = recent.len().saturating_sub(MAX_RECENT);
            recent.drain(..extra);
        });
    }

    pub fn toggle_favourite(self, text: &str) {
        self.favourites.update(|list| match list.iter().position(|f| f == text) {
            Some(at) => drop(list.remove(at)),
            None => list.push(text.to_string()),
        });
    }

    /// Tells something that is not an alert.
    pub fn show_message(self, text: String) {
        self.show_toast(None, text);
    }

    pub(super) fn show_toast(self, param: Option<Param>, text: String) {
        self.toasts.update(|toasts| {
            let id = toasts.iter().map(|t| t.id).max().unwrap_or(0) + 1;
            toasts.push(Toast { id, param, text });
            let extra = toasts.len().saturating_sub(MAX_TOASTS);
            toasts.drain(..extra);
        });
    }

    pub fn dismiss_toast(self, id: u32) {
        self.toasts.update(|toasts| toasts.retain(|t| t.id != id));
    }
}
