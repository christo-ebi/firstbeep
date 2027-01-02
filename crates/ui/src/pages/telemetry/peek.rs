use std::time::Duration;

use firstbeep_core::mission::{Card, Fits, Kind, Param, Size};
use leptos::ev::PointerEvent;
use leptos::prelude::*;
use wasm_bindgen::JsCast;

use crate::browser;
use crate::cards::CardFace;

/// So long the mouse has to rest on a row, so that nothing flickers on the way.
const REST: Duration = Duration::from_millis(250);
/// Height of the chart with its margins, in units of the text size.
const HEIGHT: f64 = 240.0;

/// A chart beside the row under the mouse.
#[derive(Clone, Copy)]
pub struct Peek {
    /// What is pointed at, and how far down the window it is.
    shown: RwSignal<Option<(Param, f64)>>,
    wanted: StoredValue<Option<Param>>,
}

impl Peek {
    pub fn new() -> Peek {
        Peek { shown: RwSignal::new(None), wanted: StoredValue::new(None) }
    }

    /// The mouse came to a row. Fingers have no way to only point.
    pub fn enter(self, param: Param, e: &PointerEvent) {
        if e.pointer_type() != "mouse" || !Fits::Numbers.takes(param) {
            return;
        }
        let row = e.current_target().and_then(|t| t.dyn_into::<web_sys::Element>().ok());
        let Some(top) = row.map(|row| row.get_bounding_client_rect().top()) else { return };
        self.wanted.set_value(Some(param));
        set_timeout(
            move || {
                if self.wanted.try_get_value().flatten() == Some(param) {
                    self.shown.try_set(Some((param, top)));
                }
            },
            REST,
        );
    }

    pub fn leave(self) {
        self.wanted.set_value(None);
        self.shown.set(None);
    }
}

#[component]
pub fn PeekChart(peek: Peek, #[prop(into)] minutes: Signal<u16>) -> impl IntoView {
    move || {
        let (param, top) = peek.shown.get()?;
        let card =
            Card { params: vec![param], minutes: minutes.get().max(15), size: Size::M, ..Card::new(Kind::Trend)? };
        let top = top.min(browser::window_size().1 - HEIGHT).max(70.0);
        Some(view! {
            <div class="card bench-card peek" style=format!("top:{top:.0}px")><CardFace card=card id="peek"/></div>
        })
    }
}
