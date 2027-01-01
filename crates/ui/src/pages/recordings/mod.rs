//! Recordings: the one being made, where they are kept, and earlier ones.

mod ask;
mod list;
mod menu;
mod present;
mod shelf;

use leptos::prelude::*;

use crate::components::PageHead;
use ask::{AskDialog, Wish};
use list::Earlier;
use menu::{Menu, MenuPopover};
use present::Present;
use shelf::ShelfState;

#[component]
pub fn RecordingsPage() -> impl IntoView {
    let state = ShelfState::new();
    let wish = RwSignal::new(None::<Wish>);
    let menu = Menu::new();
    let is_known = state.part(|_| ());
    let nothing = move || {
        if state.is_missing.get() {
            "There is no list: recordings are kept by the server, and this page is not connected to one."
        } else {
            "Loading the list"
        }
    };
    view! {
        <div class="page">
            <PageHead title="Recordings" text="Everything that crosses the link is kept here, exactly as it was."/>
            <Show
                when=move || is_known.get().is_some()
                fallback=move || view! { <section class="card"><p class="muted">{nothing}</p></section> }
            >
                <Present state=state wish=wish menu=menu/>
                <Earlier state=state menu=menu/>
                <MenuPopover state=state wish=wish menu=menu/>
            </Show>
        </div>
        <AskDialog wish=wish state=state/>
    }
}
