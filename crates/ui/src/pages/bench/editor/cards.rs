//! Chooses which subsystems have a card, in what order, and the value on each.

use firstbeep_core::mission::{Layout, Param, Subsystem};
use leptos::prelude::*;

use super::{move_to, place_after_key};
use crate::browser;
use crate::components::icon;

#[derive(Clone, Copy, PartialEq)]
pub struct Card {
    /// Shown on the card. The card is of its subsystem.
    param: Param,
    is_on: bool,
}

impl Card {
    /// One for every subsystem: shown ones first and in their order, then the others.
    pub fn all(shown: &[Param]) -> Vec<Card> {
        let has_card = |subsystem: Subsystem| shown.iter().any(|param| param.app.subsystem == subsystem);
        let hidden = Subsystem::all().filter(|subsystem| !has_card(*subsystem));
        let hidden = hidden.map(|subsystem| Card { param: subsystem.hero, is_on: false });
        shown.iter().map(|param| Card { param: *param, is_on: true }).chain(hidden).collect()
    }

    pub fn shown(cards: &[Card]) -> Vec<Param> {
        cards.iter().filter(|card| card.is_on).map(|card| card.param).collect()
    }

    fn is_of(&self, subsystem: Subsystem) -> bool {
        self.param.app.subsystem == subsystem
    }
}

#[component]
pub fn CardChoices(cards: RwSignal<Vec<Card>>) -> impl IntoView {
    let dragged = RwSignal::new(None::<Subsystem>);
    let set_all = move |is_on: bool| cards.update(|all| all.iter_mut().for_each(|card| card.is_on = is_on));
    let order = move || cards.with(|all| all.iter().map(|card| card.param.app.subsystem).collect::<Vec<_>>());
    view! {
        <header>
            <div class="grow">
                <h2>"Subsystems"</h2>
                <p class="muted">"A card for each, with the value that matters most. Drag a card to move it."</p>
            </div>
            <button type="button" class="link" on:click=move |_| cards.set(Card::all(&Layout::all_cards()))>
                "Reset cards"
            </button>
            <button type="button" class="link" on:click=move |_| set_all(false)>"Hide all cards"</button>
        </header>
        <div class="cards">
            <For
                each=order
                key=|subsystem| *subsystem
                children=move |subsystem| view! { <CardChoice subsystem=subsystem cards=cards dragged=dragged/> }
            />
        </div>
    }
}

#[component]
fn CardChoice(subsystem: Subsystem, cards: RwSignal<Vec<Card>>, dragged: RwSignal<Option<Subsystem>>) -> impl IntoView {
    let card = Memo::new(move |_| cards.with(|all| all.iter().find(|card| card.is_of(subsystem)).copied()));
    let is_on = move || card.get().is_some_and(|card| card.is_on);
    let place = move || cards.with_untracked(|all| all.iter().position(|card| card.is_of(subsystem)));
    let change = move |change: &dyn Fn(&mut Card)| {
        cards.update(|all| all.iter_mut().filter(|card| card.is_of(subsystem)).for_each(change));
    };
    let keydown = move |e: leptos::ev::KeyboardEvent| {
        if let Some(target) = place_after_key(&e, place()) {
            e.prevent_default();
            cards.update(|all| move_to(all, |card| card.is_of(subsystem), target));
            // It was taken out and put in again.
            request_animation_frame(move || browser::focus(&format!("[data-card=\"{}\"] button", subsystem.key)));
        }
    };
    let is_target = move || dragged.get().is_some_and(|other| other != subsystem);
    let drag_over = move |e: leptos::ev::DragEvent| {
        if is_target() {
            e.prevent_default();
        }
    };
    let drop_here = move |e: leptos::ev::DragEvent| {
        if let (true, Some(other), Some(target)) = (is_target(), dragged.get_untracked(), place()) {
            e.prevent_default();
            cards.update(|all| move_to(all, |card| card.is_of(other), target));
        }
        dragged.set(None);
    };
    let choose = move |e| {
        let id = event_target_value(&e);
        if let Some(param) = subsystem.params().find(|param| param.id == id) {
            change(&|card| card.param = param);
        }
    };
    let option = move |param: Param| {
        let is_chosen = move || card.get().is_some_and(|card| card.param == param);
        view! { <option value=param.id selected=is_chosen>{param.name}</option> }
    };
    view! {
        <div
            class="card card-choice"
            class:off=move || !is_on()
            class:dragged=move || dragged.get() == Some(subsystem)
            data-card=subsystem.key
            draggable="true"
            on:dragstart=move |_| dragged.set(Some(subsystem))
            on:dragend=move |_| dragged.set(None)
            on:dragover=drag_over
            on:drop=drop_here
        >
            <button
                type="button"
                role="checkbox"
                aria-checked=move || is_on().to_string()
                title="Shift and an arrow key moves it"
                on:click=move |_| change(&|card| card.is_on = !card.is_on)
                on:keydown=keydown
            >
                <b>{subsystem.name}</b><i class="box" class:on=is_on>{icon("ok")}</i>
            </button>
            <label>
                <span class="muted">"Value"</span>
                <select disabled=move || !is_on() on:change=choose>{subsystem.params().map(option).collect_view()}</select>
            </label>
        </div>
    }
}

#[cfg(test)]
mod tests {
    use firstbeep_core::mission::demo::{params, subsystems};

    use super::*;

    #[test]
    fn hidden_cards_are_offered_after_the_shown_ones() {
        let cards = Card::all(&[params::MODE, params::BUS_V]);
        assert_eq!(cards.len(), Subsystem::all().count());
        assert!(cards[0].is_of(subsystems::OBC) && cards[1].is_of(subsystems::EPS) && !cards[2].is_on);
        assert_eq!(Card::shown(&cards), [params::MODE, params::BUS_V]);
        assert_eq!(Card::shown(&Card::all(&Layout::all_cards())), Layout::all_cards());
    }
}
