use firstbeep_core::mission::{Card, Kind, Size};
use leptos::prelude::*;

use super::{Draft, Open};
use crate::browser;
use crate::cards::catalog::entry_of;
use crate::components::{Choice, icon};

/// What can be done with a card while the page is arranged.
#[component]
pub fn CardTools(id: u32, card: Card, draft: Draft) -> impl IntoView {
    let kind = card.kind;
    let name = entry_of(kind).name;
    let step = move |by: isize| {
        draft.step(id, by);
        // It was taken out and put in again, so the keyboard would lose it.
        let button = if by < 0 { "earlier" } else { "later" };
        request_animation_frame(move || browser::focus(&format!("[data-card=\"{id}\"] .{button}")));
    };
    let place = Memo::new(move |_| draft.items.with(|items| items.iter().position(|item| item.id == id)));
    let is_last = Memo::new(move |_| draft.items.with(|items| items.last().is_some_and(|item| item.id == id)));
    let size = |(size, key): (Size, &'static str)| {
        let is_on = card.size == size;
        let title = ["One column wide", "Two columns wide", "As wide as the page"];
        let title = Size::ALL.iter().position(|(own, _)| *own == size).and_then(|i| title.get(i)).copied();
        view! {
            <Choice is_on=is_on on_choose=move || draft.resize(id, size) title=title.unwrap_or_default()>
                {key.to_uppercase()}
            </Choice>
        }
    };
    let settings = move |_| draft.open.set(if card.kind == Kind::Tiles { Open::Tiles } else { Open::Card(id) });
    view! {
        <div class="card-tools" role="group" aria-label=format!("Arrange {name}")>
            <span
                class="handle"
                title="Drag to move the card"
                aria-hidden="true"
                on:pointerdown=move |e| draft.drag.grip(id, &e)
            >
                {icon("grip")}
            </span>
            <button
                type="button"
                class="earlier"
                aria-label="Move earlier"
                title="Move earlier"
                disabled=move || place.get() == Some(0)
                on:click=move |_| step(-1)
            >
                {icon("back")}
            </button>
            <button
                type="button"
                class="later"
                aria-label="Move later"
                title="Move later"
                disabled=move || is_last.get()
                on:click=move |_| step(1)
            >
                {icon("forward")}
            </button>
            <div class="seg" role="group" aria-label="Size">{Size::ALL.map(size).collect_view()}</div>
            <span class="grow"></span>
            <button
                type="button"
                class:wide={kind == Kind::Tiles}
                aria-label="Settings of this card"
                title="Settings"
                on:click=settings
            >
                {icon("settings")}{(kind == Kind::Tiles).then_some("Arrange tiles")}
            </button>
            <button type="button" aria-label="Remove this card" title="Remove" on:click=move |_| draft.remove(id)>
                {icon("close")}
            </button>
        </div>
    }
}
