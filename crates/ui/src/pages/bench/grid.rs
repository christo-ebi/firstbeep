use firstbeep_core::mission::{Card, Kind, Param, Size, Subsystem};
use leptos::prelude::*;

use super::editing::{CardTools, Draft, is_on_control};
use super::map::HealthMap;
use crate::cards::CardFace;
use crate::components::icon;

/// Subsystems with the parameters that have a tile.
pub type Tiles = Vec<(Subsystem, Vec<Param>)>;

/// A card on the page. The number stays with it while it is moved.
#[derive(Clone, PartialEq, Debug)]
pub struct Item {
    pub id: u32,
    pub card: Card,
}

impl Item {
    pub fn numbered(cards: &[Card]) -> Vec<Item> {
        (0..).zip(cards).map(|(id, card)| Item { id, card: card.clone() }).collect()
    }
}

fn size_class(size: Size) -> &'static str {
    match size {
        Size::S => "s",
        Size::M => "m",
        Size::L => "l",
    }
}

#[component]
pub fn Grid(items: Memo<Vec<Item>>, tiles: Memo<Tiles>, draft: Draft) -> impl IntoView {
    // A card with other settings is another card. One that moved is the same.
    let key = |item: &Item| format!("{} {:?}", item.id, item.card);
    view! {
        <div class="cards">
            <For each=move || items.get() key=key children=move |item| view! { <Slot item=item tiles=tiles draft=draft/> }/>
            <Show when=move || draft.is_on.get() && !draft.is_full()>
                <button type="button" class="adder" on:click=move |_| draft.add()>
                    {icon("plus")}<b>"Add a card"</b>
                </button>
            </Show>
        </div>
    }
}

/// One place in the grid. While the page is arranged, a card can be dragged onto
/// another, which makes room.
#[component]
fn Slot(item: Item, tiles: Memo<Tiles>, draft: Draft) -> impl IntoView {
    let Item { id, card } = item;
    let kind = card.kind;
    let class = format!("card bench-card k-{} {}", kind.spec().key, size_class(card.size));
    let content = match kind {
        Kind::Tiles => view! { <HealthMap tiles=tiles/> }.into_any(),
        _ => view! { <CardFace card=card.clone() id=format!("card-{id}") place=id/> }.into_any(),
    };
    let tools = move || draft.is_on.get().then(|| view! { <CardTools id=id card=card.clone() draft=draft/> });
    view! {
        <section
            class=class
            class:dragged=move || draft.drag.is_dragged(id)
            class:target=move || draft.drag.is_over(id)
            data-card=id
            on:pointerdown=move |e| if draft.is_on.get_untracked() && !is_on_control(&e) { draft.drag.press(id, &e) }
        >
            {tools}
            {content}
        </section>
    }
}
