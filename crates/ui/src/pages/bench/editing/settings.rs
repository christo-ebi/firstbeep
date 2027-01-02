use firstbeep_core::format;
use firstbeep_core::mission::{Card, Command, Kind, MOST_MINUTES, Param, Size, Subsystem};
use leptos::prelude::*;

use crate::components::{Choice, icon};

/// Times to look back that are offered, in minutes.
const TIMES: [u16; 5] = [5, 15, 30, 60, 240];

/// Changes a card, as far as the result makes sense.
fn change(card: RwSignal<Option<Card>>, change: impl FnOnce(&mut Card)) {
    card.update(|card| {
        if let Some(own) = card {
            let mut new = own.clone();
            change(&mut new);
            *own = new.completed().unwrap_or_else(|| own.clone());
        }
    });
}

/// What a card is about: parameters, command, time and size.
#[component]
pub fn CardSettings(card: RwSignal<Option<Card>>) -> impl IntoView {
    let kind = Memo::new(move |_| card.with(|card| card.as_ref().map(|card| card.kind)));
    let minutes = Memo::new(move |_| card.with(|card| card.as_ref().map_or(0, |card| card.minutes)));
    let size = Memo::new(move |_| card.with(|card| card.as_ref().map(|card| card.size)));
    let time = move |choice: u16| {
        view! {
            <Choice
                is_on=Signal::derive(move || minutes.get() == choice)
                on_choose=move || change(card, |card| card.minutes = choice)
            >
                {format::span(f64::from(choice) * 60.0)}
            </Choice>
        }
    };
    let size_choice = move |(choice, key): (Size, &'static str)| {
        view! {
            <Choice
                is_on=Signal::derive(move || size.get() == Some(choice))
                on_choose=move || change(card, |card| card.size = choice)
            >
                {key.to_uppercase()}
            </Choice>
        }
    };
    let length = move |e| {
        if let Ok(minutes) = event_target_value(&e).parse::<u16>() {
            change(card, |card| card.minutes = minutes);
        }
    };
    let look_back = move |kind: Kind| {
        match (kind, kind.spec().minutes) {
        (_, None) => ().into_any(),
        (Kind::Orbit, _) => view! {
            <label>
                <span>"One orbit takes, in minutes"</span>
                <input type="number" min="1" max=MOST_MINUTES prop:value=move || minutes.get().to_string() on:change=length/>
            </label>
        }
        .into_any(),
        _ => view! {
            <div role="group" aria-label="Time">
                <span>"Time"</span>
                <div class="seg">{TIMES.map(time).collect_view()}</div>
            </div>
        }
        .into_any(),
    }
    };
    view! {
        <div class="card-settings">
            {move || kind.get().map(|kind| {
                view! {
                    {kind.spec().has_command.then(|| view! { <CommandChoice card=card/> })}
                    {(kind.spec().params.1 > 0).then(|| view! { <ParamChoices card=card kind=kind/> })}
                    {look_back(kind)}
                }
            })}
            <div role="group" aria-label="Size">
                <span>"Size"</span>
                <div class="seg">{Size::ALL.map(size_choice).collect_view()}</div>
            </div>
        </div>
    }
}

#[component]
fn CommandChoice(card: RwSignal<Option<Card>>) -> impl IntoView {
    let chosen = Memo::new(move |_| card.with(|card| card.as_ref().and_then(|card| card.command)));
    let choose = move |e| {
        let command = Command::by_path(&event_target_value(&e));
        change(card, |card| {
            card.command = command;
            // The value that shows best what the command did.
            card.params = command.map(|command| command.shows).into_iter().collect();
        });
    };
    let option = move |command: Command| {
        view! {
            <option value=command.path() selected=move || chosen.get() == Some(command)>
                {format!("{}, {}", command.title, command.path())}
            </option>
        }
    };
    view! {
        <label>
            <span>"Command"</span>
            <select on:change=choose>{Command::offered().map(option).collect_view()}</select>
        </label>
    }
}

/// One list for each parameter on the card, and a button for one more.
#[component]
fn ParamChoices(card: RwSignal<Option<Card>>, kind: Kind) -> impl IntoView {
    let spec = kind.spec();
    let (least, most) = spec.params;
    let params = Memo::new(move |_| card.with(|card| card.as_ref().map(|c| c.params.clone()).unwrap_or_default()));
    let fits = spec.fits;
    let fitting = move || Param::all().filter(move |param| fits.takes(*param));
    let left = move || fitting().find(|param| params.with(|params| !params.contains(param)));
    let add = move |_| {
        if let Some(param) = left() {
            change(card, |card| card.params.push(param));
        }
    };
    let choice = move |(place, own): (usize, Param)| {
        let choose = move |e| {
            if let Some(param) = Param::by_path(&event_target_value(&e)) {
                change(card, |card| {
                    // Chosen already: the two change places.
                    if let Some(other) = card.params.iter().position(|p| *p == param) {
                        let last = card.params.len().saturating_sub(1);
                        card.params.swap(place.min(last), other);
                    } else if let Some(slot) = card.params.get_mut(place) {
                        *slot = param;
                    }
                });
            }
        };
        let remove = move |_| change(card, |card| card.params.retain(|param| *param != own));
        let group = |subsystem: Subsystem| {
            let option = |param: Param| {
                view! { <option value=param.path() selected=param == own>{format!("{}, {}", param.name, param.path())}</option> }
            };
            let options: Vec<_> = subsystem.params().filter(|param| fits.takes(*param)).map(option).collect();
            (!options.is_empty()).then(|| view! { <optgroup label=subsystem.name>{options}</optgroup> })
        };
        let can_remove = move || params.with(Vec::len) > least;
        view! {
            <div class="param-choice">
                <select aria-label="Parameter" on:change=choose>{Subsystem::all().map(group).collect_view()}</select>
                <Show when=can_remove>
                    <button type="button" aria-label="Remove this parameter" on:click=remove>{icon("close")}</button>
                </Show>
            </div>
        }
    };
    let numbered = move || params.get().into_iter().enumerate().collect::<Vec<_>>();
    view! {
        <div role="group" aria-label="Parameters">
            <span>{if most == 1 { "Parameter" } else { "Parameters" }}</span>
            <For
                each=numbered
                key=|(place, param)| (*place, *param)
                children=choice
            />
            <Show when=move || params.with(Vec::len) < most && left().is_some()>
                <button type="button" class="link" on:click=add>"Add a parameter"</button>
            </Show>
        </div>
    }
}
