//! When the command box is open, and when only its button is there. Like the
//! sidebar, it is either kept open, or open only while it is used.

use std::time::Duration;

use leptos::ev::{FocusEvent, PointerEvent};
use leptos::prelude::*;
use wasm_bindgen::JsCast;
use web_sys::{Element, EventTarget};

use crate::browser;
use crate::state::Ctx;

/// The mouse may slip off for a moment.
const CLOSE_AFTER: Duration = Duration::from_millis(600);
/// The click that opens the box is no click beside it, in seconds.
const SAME_CLICK: f64 = 0.3;
const PLACE: &str = ".cmdbox-wrap";

#[derive(Clone, Copy)]
pub(super) struct Fold {
    ctx: Ctx,
    /// Opened for now. Only counts while the box is not kept open.
    is_used: RwSignal<bool>,
    opened_at: StoredValue<f64>,
    /// Numbers the times that the mouse came or went, so that an earlier timer
    /// does nothing.
    moves: StoredValue<u32>,
}

impl Fold {
    pub(super) fn new(ctx: Ctx) -> Fold {
        let is_used = RwSignal::new(false);
        let fold = Fold { ctx, is_used, opened_at: StoredValue::new(0.0), moves: StoredValue::new(0) };
        // Not before the click has done what it was for, which could need the
        // place that the box gives free.
        let click = window_event_listener(leptos::ev::click, move |e| {
            let is_same = browser::own_clock() - fold.opened_at.get_value() < SAME_CLICK;
            if !is_same && is_beside(e.target()) {
                fold.close();
            }
        });
        on_cleanup(move || click.remove());
        fold
    }

    pub(super) fn is_kept(self) -> bool {
        self.ctx.settings.keeps_box.get()
    }

    pub(super) fn is_small(self) -> bool {
        !self.is_kept() && !self.is_used.get()
    }

    pub(super) fn open(self) {
        self.opened_at.set_value(browser::own_clock());
        self.is_used.set(true);
    }

    /// Does nothing if the box is kept open. What was typed stays.
    pub(super) fn close(self) {
        if self.is_used.get_untracked() {
            self.is_used.set(false);
        }
    }

    /// Keeps it open from now on, or makes it small and lets it open when used.
    pub(super) fn toggle(self) {
        self.ctx.settings.keeps_box.update(|keeps| *keeps = !*keeps);
        self.is_used.set(false);
    }

    pub(super) fn enter(self) {
        self.moves.update_value(|moves| *moves = moves.wrapping_add(1));
    }

    /// Closes soon, unless something is being written. Fingers do not hover.
    pub(super) fn leave(self, e: &PointerEvent) {
        if e.pointer_type() != "mouse" {
            return;
        }
        self.enter();
        let mine = self.moves.get_value();
        let close = move || {
            let is_empty = self.ctx.desk.draft.with_untracked(|text| text.trim().is_empty());
            if self.moves.try_get_value() == Some(mine) && is_empty {
                self.close();
            }
        };
        set_timeout(close, CLOSE_AFTER);
    }

    /// The keyboard went on to something else.
    pub(super) fn lose_focus(self, e: &FocusEvent) {
        if is_beside(e.related_target()) {
            self.close();
        }
    }
}

/// Whether this is a part of the page, and not of the command box. What has just
/// disappeared, such as a suggestion that was taken, does not count.
fn is_beside(target: Option<EventTarget>) -> bool {
    let element = target.and_then(|target| target.dyn_into::<Element>().ok());
    element.is_some_and(|element| element.is_connected() && matches!(element.closest(PLACE), Ok(None)))
}
