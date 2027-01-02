use firstbeep_core::mission::{Card, Kind};
use leptos::html::Input;
use leptos::prelude::*;

use super::settings::CardSettings;
use super::tiles::TilesEditor;
use super::{Draft, Open};
use crate::cards::CardFace;
use crate::cards::catalog::{Group, entry_of};
use crate::components::{icon, matches};

/// What is open above the page while it is arranged.
#[component]
pub fn Editor(draft: Draft) -> impl IntoView {
    let close = move || draft.open.set(Open::Nothing);
    let keys = window_event_listener(leptos::ev::keydown, move |e| {
        if e.key() == "Escape" {
            close();
        }
    });
    on_cleanup(move || keys.remove());
    let content = move || match draft.open.get() {
        Open::Nothing => ().into_any(),
        Open::Tiles => view! {
            <Dialog title="Coloured tiles" draft=draft>
                <TilesEditor tiles=draft.tiles/>
                <footer><button type="button" class="btn solid" on:click=move |_| close()>"Done"</button></footer>
            </Dialog>
        }
        .into_any(),
        Open::Add => view! { <Chooser draft=draft before=None/> }.into_any(),
        Open::Card(id) => {
            let card = draft.items.with_untracked(|items| items.iter().find(|item| item.id == id).cloned());
            card.map(|item| view! { <Chooser draft=draft before=Some((id, item.card))/> }).into_any()
        }
    };
    view! { {content} }
}

#[component]
fn Dialog(#[prop(into)] title: String, draft: Draft, children: Children) -> impl IntoView {
    let close = move |_| draft.open.set(Open::Nothing);
    view! {
        <div class="scrim" on:click=close></div>
        <div class="dialog card-dialog" role="dialog" aria-modal="true" aria-label=title.clone()>
            <header>
                <h1>{title.clone()}</h1>
                <button type="button" class="icon-btn" aria-label="Close" on:click=close>{icon("close")}</button>
            </header>
            {children()}
        </div>
    }
}

/// Chooses a kind and what it is about, with the real card beside it.
#[component]
fn Chooser(draft: Draft, before: Option<(u32, Card)>) -> impl IntoView {
    let id = before.as_ref().map(|(id, _)| *id);
    let card = RwSignal::new(before.map(|(_, card)| card).or_else(|| Card::new(Kind::Trend)));
    let search = RwSignal::new(String::new());
    let field = NodeRef::<Input>::new();
    Effect::new(move |_| {
        if let Some(field) = field.get() {
            let _ = field.focus();
        }
    });
    let finish = move |_| {
        if let Some(card) = card.get_untracked() {
            match id {
                Some(id) => draft.change(id, |own| own.clone_from(&card)),
                None => draft.insert(card),
            }
        }
        draft.open.set(Open::Nothing);
    };
    let preview = move || {
        card.get().map(|card| match card.kind {
            Kind::Tiles => view! { <p class="nothing">"Every parameter as a coloured tile"</p> }.into_any(),
            _ => view! { <CardFace card=card id="preview"/> }.into_any(),
        })
    };
    let title = if id.is_some() { "Change the card" } else { "Add a card" };
    view! {
        <Dialog title=title draft=draft>
            <div class="chooser">
                <div class="card-kinds">
                    <label class="field-search">
                        {icon("search")}
                        <input
                            node_ref=field
                            type="search"
                            placeholder="Search kinds of cards"
                            aria-label="Search kinds of cards"
                            on:input=move |e| search.set(event_target_value(&e))
                        />
                    </label>
                    <Kinds card=card search=search draft=draft/>
                </div>
                <div class="card-setup">
                    <section class="card bench-card" aria-label="Preview">{preview}</section>
                    <CardSettings card=card/>
                    <footer>
                        <button type="button" class="btn" on:click=move |_| draft.open.set(Open::Nothing)>"Cancel"</button>
                        <button type="button" class="btn solid" disabled=move || card.with(Option::is_none) on:click=finish>
                            {if id.is_some() { "Done" } else { "Add card" }}
                        </button>
                    </footer>
                </div>
            </div>
        </Dialog>
    }
}

/// All kinds in their groups, as far as this mission has something to show on them.
#[component]
fn Kinds(card: RwSignal<Option<Card>>, search: RwSignal<String>, draft: Draft) -> impl IntoView {
    let offers = |kind: Kind| match kind {
        // Twice the same would only take room.
        Kind::Tiles => !draft.has(kind),
        _ => Card::new(kind).is_some(),
    };
    let offered: Vec<Kind> = untrack(|| Kind::ALL.iter().copied().filter(|kind| offers(*kind)).collect());
    let button = move |kind: Kind| {
        let entry = entry_of(kind);
        let is_on = move || card.with(|card| card.as_ref().is_some_and(|card| card.kind == kind));
        // What was chosen already stays, where the new kind can show it.
        let choose = move |_| {
            card.update(|card| {
                let params = card.as_ref().map(|card| card.params.clone()).unwrap_or_default();
                *card = Card::new(kind).and_then(|new| Card { params, ..new }.completed());
            });
        };
        view! {
            <button type="button" class="card-kind" class:on=is_on aria-pressed=move || is_on().to_string() on:click=choose>
                <b>{entry.name}</b>
                <small>{entry.about}</small>
            </button>
        }
    };
    let found = Memo::new(move |_| {
        let fits = |kind: &Kind| {
            let entry = entry_of(*kind);
            search.with(|search| matches(search, &format!("{} {} {}", entry.name, entry.about, entry.read)))
        };
        offered.iter().copied().filter(fits).collect::<Vec<_>>()
    });
    let group = move |(group, title): (Group, &'static str)| {
        let kinds: Vec<Kind> = found.get().into_iter().filter(|kind| entry_of(*kind).group == group).collect();
        (!kinds.is_empty()).then(|| view! { <h3>{title}</h3><div>{kinds.into_iter().map(button).collect_view()}</div> })
    };
    view! {
        {move || Group::ALL.map(group).collect_view()}
        <Show when=move || found.with(Vec::is_empty)>
            <p class="muted">"No kind matches “"{move || search.get()}"”"</p>
        </Show>
    }
}
