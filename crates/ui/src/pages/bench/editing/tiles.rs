//! Chooses which parameters have a tile, and in what order.

use firstbeep_core::mission::{Param, Subsystem};
use leptos::prelude::*;

use super::drag::{Drag, attribute};
use super::move_to;
use crate::browser;
use crate::components::icon;
use crate::pages::bench::grid::Tiles;

/// A parameter, and whether it is shown.
type Choice = (Param, bool);

/// All subsystems, each with all of its parameters.
type Groups = RwSignal<Vec<(Subsystem, RwSignal<Vec<Choice>>)>>;

/// What scrolls while something is dragged.
const SCROLLER: &str = ".tiles-editor";

/// Puts a parameter where another one of the same subsystem is.
fn move_tile(groups: Groups, moved: Param, to: Param) {
    let group =
        groups.with_untracked(|all| all.iter().find(|(own, _)| *own == moved.app.subsystem).map(|(_, own)| *own));
    if let Some(choices) = group {
        choices.update(|all| {
            if let Some(target) = all.iter().position(|(own, _)| *own == to) {
                move_to(all, |(own, _)| *own == moved, target);
            }
        });
    }
}

fn move_group(groups: Groups, moved: Subsystem, to: Subsystem) {
    groups.update(|all| {
        if let Some(target) = all.iter().position(|(own, _)| *own == to) {
            move_to(all, |(own, _)| *own == moved, target);
        }
    });
}

/// The choice while it is being made.
#[derive(Clone, Copy)]
struct TileDraft {
    subsystems: Groups,
    /// Moves a parameter within its subsystem.
    tile_drag: Drag<Param>,
    /// Moves a subsystem with all of its parameters.
    group_drag: Drag<Subsystem>,
}

impl TileDraft {
    /// Shown ones first and in their order, then the others.
    fn new(tiles: &Tiles) -> TileDraft {
        let shown = tiles.iter().map(|(subsystem, _)| *subsystem);
        let hidden = Subsystem::all().filter(|subsystem| tiles.iter().all(|(shown, _)| shown != subsystem));
        let choices = |subsystem: Subsystem| {
            let own = tiles.iter().find(|(own, _)| *own == subsystem);
            let shown = own.map_or(&[][..], |(_, params)| params);
            let hidden = subsystem.params().filter(|param| !shown.contains(param)).map(|param| (param, false));
            (subsystem, RwSignal::new(shown.iter().map(|param| (*param, true)).chain(hidden).collect()))
        };
        let subsystems = RwSignal::new(shown.chain(hidden).map(choices).collect::<Vec<_>>());
        let find_tile = |element: &web_sys::Element| Param::by_path(&attribute(element, "data-param")?);
        let find_group = |element: &web_sys::Element| Subsystem::by_key(&attribute(element, "data-group")?);
        TileDraft {
            subsystems,
            tile_drag: Drag::new(find_tile, SCROLLER, move |moved, to| move_tile(subsystems, moved, to)),
            group_drag: Drag::new(find_group, SCROLLER, move |moved, to| move_group(subsystems, moved, to)),
        }
    }

    fn tiles(self) -> Tiles {
        let shown = |choices: &[Choice]| choices.iter().filter(|(_, is_on)| *is_on).map(|(param, _)| *param).collect();
        let subsystems =
            self.subsystems.get().into_iter().map(|(subsystem, choices)| (subsystem, choices.with(|all| shown(all))));
        subsystems.filter(|(_, params): &(Subsystem, Vec<Param>)| !params.is_empty()).collect()
    }

    fn set_all(self, is_on: bool) {
        for (_, choices) in self.subsystems.get_untracked() {
            choices.update(|all| all.iter_mut().for_each(|(_, shown)| *shown = is_on));
        }
    }
}

/// Where a key press moves an entry that is at a place: Shift and an arrow.
fn place_after_key(e: &leptos::ev::KeyboardEvent, place: Option<usize>) -> Option<usize> {
    let step = match e.key().as_str() {
        "ArrowLeft" | "ArrowUp" => -1,
        "ArrowRight" | "ArrowDown" => 1,
        _ => return None,
    };
    place?.checked_add_signed(step).filter(|_| e.shift_key())
}

/// Chooses the parameters on the card with the coloured tiles.
#[component]
pub fn TilesEditor(tiles: RwSignal<Tiles>) -> impl IntoView {
    let draft = TileDraft::new(&tiles.get_untracked());
    draft.tile_drag.listen();
    draft.group_drag.listen();
    let chosen = Memo::new(move |_| draft.tiles());
    let count = Memo::new(move |_| chosen.with(|tiles| tiles.iter().map(|(_, params)| params.len()).sum::<usize>()));
    // At least one is always shown, or the card would be empty.
    Effect::new(move |_| {
        if count.get() > 0 {
            tiles.set(chosen.get());
        }
    });
    let everything = move |_| {
        for (subsystem, choices) in draft.subsystems.get_untracked() {
            choices.set(subsystem.params().map(|param| (param, true)).collect());
        }
        draft.subsystems.update(|subsystems| subsystems.sort_by_key(|(subsystem, _)| *subsystem));
    };
    let group =
        move |(subsystem, choices)| view! { <SubsystemChoices subsystem=subsystem choices=choices draft=draft/> };
    view! {
        <div class="tiles-editor">
            <p class="muted">
                "Drag the dots to move a parameter, or a whole subsystem. Hidden parameters are still received, checked \
                and recorded, and they appear by themselves while they are out of limits."
            </p>
            <div class="row">
                <b class="num">{move || format!("{} of {} parameters shown", count.get(), Param::all().count())}</b>
                <span class="row">
                    <button type="button" class="link" on:click=everything>"Show everything"</button>
                    <button type="button" class="link" on:click=move |_| draft.set_all(false)>"Hide everything"</button>
                </span>
            </div>
            <div class="map">
                <For each=move || draft.subsystems.get() key=|(subsystem, _)| *subsystem children=group/>
            </div>
        </div>
    }
}

#[component]
fn SubsystemChoices(subsystem: Subsystem, choices: RwSignal<Vec<Choice>>, draft: TileDraft) -> impl IntoView {
    let shown = move || choices.with(|all| all.iter().filter(|(_, is_on)| *is_on).count());
    let all = move || choices.with(Vec::len);
    let toggle_all = move |_| {
        let is_on = shown() == 0;
        choices.update(|all| all.iter_mut().for_each(|(_, shown)| *shown = is_on));
    };
    let drag = draft.group_drag;
    let keydown = move |e: leptos::ev::KeyboardEvent| {
        let place = draft.subsystems.with_untracked(|all| all.iter().position(|(own, _)| *own == subsystem));
        if let Some(target) = place_after_key(&e, place) {
            e.prevent_default();
            draft.subsystems.update(|all| move_to(all, |(own, _)| *own == subsystem, target));
            request_animation_frame(move || browser::focus(&format!("[data-group=\"{}\"] .handle", subsystem.key)));
        }
    };
    view! {
        <div
            class="map-group"
            class:dragged=move || drag.is_dragged(subsystem)
            class:target=move || drag.is_over(subsystem)
            data-group=subsystem.key
        >
            <div class="map-title">
                <button
                    type="button"
                    class="handle"
                    aria-label=format!("Move {}", subsystem.name)
                    title="Drag to move the subsystem. Shift and an arrow key moves it too"
                    on:pointerdown=move |e| drag.grip(subsystem, &e)
                    on:keydown=keydown
                >
                    {icon("grip")}
                </button>
                <b class="grow">{subsystem.name}</b>
                <span class="num">
                    {move || format!("{} of {} ", shown(), all())}
                    <button type="button" class="link" on:click=toggle_all>
                        {move || if shown() == 0 { "Show" } else { "Hide" }}
                    </button>
                </span>
            </div>
            <div class="tiles">
                <For
                    each=move || choices.with(|all| all.iter().map(|(param, _)| *param).collect::<Vec<_>>())
                    key=|param| *param
                    children=move |param| view! { <ChoiceTile param=param choices=choices draft=draft/> }
                />
            </div>
        </div>
    }
}

#[component]
fn ChoiceTile(param: Param, choices: RwSignal<Vec<Choice>>, draft: TileDraft) -> impl IntoView {
    let is_on = move || choices.with(|all| all.iter().any(|(own, is_on)| *own == param && *is_on));
    let place = move || choices.with_untracked(|all| all.iter().position(|(own, _)| *own == param));
    let drag = draft.tile_drag;
    let toggle = move |_| {
        if !drag.was_drag() {
            choices.update(|all| {
                all.iter_mut().filter(|(own, _)| *own == param).for_each(|(_, is_on)| *is_on = !*is_on);
            });
        }
    };
    // Only within its own subsystem.
    let is_target = move || {
        let is_ours = |other: Param| other.app.subsystem == param.app.subsystem;
        drag.is_over(param) && drag.dragged().is_some_and(is_ours)
    };
    let keydown = move |e: leptos::ev::KeyboardEvent| {
        if let Some(target) = place_after_key(&e, place()) {
            e.prevent_default();
            choices.update(|all| move_to(all, |(own, _)| *own == param, target));
            // It was taken out and put in again.
            request_animation_frame(move || browser::focus(&format!("[data-param=\"{}\"]", param.path())));
        }
    };
    view! {
        <button
            type="button"
            class="tile choice"
            class:off=move || !is_on()
            class:dragged=move || drag.is_dragged(param)
            class:target=is_target
            data-param=param.path()
            role="checkbox"
            aria-checked=move || is_on().to_string()
            title=format!("{}. Shift and an arrow key moves it", param.path())
            on:click=toggle
            on:keydown=keydown
            on:pointerdown=move |e| drag.press(param, &e)
        >
            <span>{param.name}</span>
            <small class="mono">{param.id}</small>
            <i class="box" class:on=is_on>{icon("ok")}</i>
            <i class="handle" on:pointerdown=move |e| drag.grip(param, &e) on:click=|e| e.stop_propagation()>
                {icon("grip")}
            </i>
        </button>
    }
}

#[cfg(test)]
mod tests {
    use firstbeep_core::mission::demo::{params, subsystems};

    use super::*;

    #[test]
    fn a_draft_keeps_the_order_and_offers_the_rest() {
        let tiles = vec![(subsystems::OBC, vec![params::MODE]), (subsystems::EPS, vec![params::BUS_I, params::BUS_V])];
        let draft = TileDraft::new(&tiles);
        assert_eq!(draft.tiles(), tiles);
        let choices = draft.subsystems.get_untracked();
        assert_eq!((choices.len(), choices[1].0), (Subsystem::all().count(), subsystems::EPS));
        choices[1].1.update(|all| move_to(all, |(own, _)| *own == params::BUS_V, 0));
        assert_eq!(draft.tiles()[1].1, [params::BUS_V, params::BUS_I]);
        // A place that does not exist changes nothing.
        choices[1].1.update(|all| move_to(all, |(own, _)| *own == params::BUS_V, 999));
        assert_eq!(draft.tiles()[1].1, [params::BUS_V, params::BUS_I]);
        // Dragging finds the places by what is under the pointer.
        move_tile(draft.subsystems, params::BUS_I, params::BUS_V);
        move_group(draft.subsystems, subsystems::EPS, subsystems::OBC);
        assert_eq!(draft.tiles()[0], (subsystems::EPS, vec![params::BUS_I, params::BUS_V]));
        // A parameter stays in its subsystem.
        move_tile(draft.subsystems, params::BUS_I, params::MODE);
        assert_eq!(draft.tiles()[0].1, [params::BUS_I, params::BUS_V]);
        draft.set_all(false);
        assert!(draft.tiles().is_empty());
    }
}
