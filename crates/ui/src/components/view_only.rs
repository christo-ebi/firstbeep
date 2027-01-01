use leptos::prelude::*;

use super::{icon, place_by_id};
use crate::state::use_ctx;

/// Says why the buttons next to it are grey, where nothing can be commanded. If
/// someone else has control, it also leads to where one can ask for it.
#[component]
pub fn ViewOnlyNote() -> impl IntoView {
    let ctx = use_ctx();
    let why = Memo::new(move |_| ctx.view_only());
    let can_ask = Memo::new(move |_| ctx.link.with(|view| view.me != 0));
    let ask = move || {
        can_ask.get().then(|| {
            view! {
                <button
                    type="button"
                    class="link"
                    popovertarget="control-menu"
                    on:click=|e| place_by_id(&e, "control-menu")
                >
                    "Get control"
                </button>
            }
        })
    };
    move || why.get().map(|why| view! { <p class="view-only">{icon("lock")}<span>{why}</span>{ask}</p> })
}
