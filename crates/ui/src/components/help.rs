use leptos::html::Div;
use leptos::prelude::*;
use wasm_bindgen::JsCast;

use crate::browser;

/// Space between a popover and the edge of the window, in pixels.
const MARGIN: f64 = 12.0;
const GAP: f64 = 6.0;

/// Puts a popover next to the button that opens it, inside the window.
pub fn place_popover(event: &leptos::ev::MouseEvent, popover: &NodeRef<Div>) {
    if let Some(popover) = popover.get_untracked() {
        place(event, popover.into());
    }
}

/// The same, for one that is somewhere else on the page.
pub fn place_by_id(event: &leptos::ev::MouseEvent, id: &str) {
    let popover = document().get_element_by_id(id);
    popover.into_iter().for_each(|popover| place(event, popover));
}

fn place(event: &leptos::ev::MouseEvent, popover: web_sys::Element) {
    let button = event.current_target().and_then(|t| t.dyn_into::<web_sys::Element>().ok());
    let Some(button) = button else { return };
    let anchor = button.get_bounding_client_rect();
    let (width, height) = browser::window_size();
    // Its own size is only known once it is open, so measure on the next frame.
    let _ = popover.set_attribute("style", "visibility:hidden");
    request_animation_frame(move || {
        let own = popover.get_bounding_client_rect();
        let left = anchor.left().min(width - own.width() - MARGIN).max(MARGIN);
        let below = anchor.bottom() + GAP;
        let fits_below = below + own.height() < height - MARGIN;
        let top = if fits_below { below } else { (anchor.top() - own.height() - GAP).max(MARGIN) };
        let _ = popover.set_attribute("style", &format!("left:{left:.0}px;top:{top:.0}px"));
    });
}

/// A "?" that explains how to read something.
#[component]
pub fn Help(#[prop(into)] id: String, title: &'static str, children: Children) -> impl IntoView {
    let popover = NodeRef::<Div>::new();
    view! {
        <button
            type="button"
            class="help"
            popovertarget=id.clone()
            aria-label=format!("Help: {title}")
            title=title
            on:click=move |e| {
                e.stop_propagation();
                place_popover(&e, &popover);
            }
        >
            "?"
        </button>
        <div node_ref=popover id=id popover="auto" class="pop help-pop"><b>{title}</b>{children()}</div>
    }
}
