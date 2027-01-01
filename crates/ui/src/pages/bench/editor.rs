//! Chooses which parameters the Bench page shows, and in what order.

use firstbeep_core::mission::{Layout, Param, Unit};
use leptos::prelude::*;

use crate::browser;
use crate::components::icon;
use crate::state::{save_bench, use_ctx};

/// A parameter, and whether it is shown.
type Choice = (Param, bool);

/// The choice while it is being made: all units with all of their parameters.
#[derive(Clone, Copy)]
struct Draft {
    units: RwSignal<Vec<(Unit, RwSignal<Vec<Choice>>)>>,
    /// What is being dragged.
    dragged: RwSignal<Option<Param>>,
}

impl Draft {
    /// Shown ones first and in their order, then the others.
    fn new(layout: &Layout) -> Draft {
        let shown = layout.0.iter().map(|(unit, _)| *unit);
        let hidden = Unit::all().filter(|unit| layout.0.iter().all(|(shown, _)| shown != unit));
        let choices = |unit: Unit| {
            let shown = layout.of(unit);
            let hidden = unit.params().filter(|param| !shown.contains(param)).map(|param| (param, false));
            (unit, RwSignal::new(shown.iter().map(|param| (*param, true)).chain(hidden).collect()))
        };
        let units = shown.chain(hidden).map(choices).collect();
        Draft { units: RwSignal::new(units), dragged: RwSignal::new(None) }
    }

    fn layout(self) -> Layout {
        let shown = |choices: &[Choice]| choices.iter().filter(|(_, is_on)| *is_on).map(|(param, _)| *param).collect();
        let units = self.units.get().into_iter().map(|(unit, choices)| (unit, choices.with(|all| shown(all))));
        Layout(units.filter(|(_, params): &(Unit, Vec<Param>)| !params.is_empty()).collect())
    }

    fn set_all(self, is_on: bool) {
        for (_, choices) in self.units.get_untracked() {
            choices.update(|all| all.iter_mut().for_each(|(_, shown)| *shown = is_on));
        }
    }
}

/// Moves an entry to the place of another, and those between make room.
fn move_to(choices: &mut Vec<Choice>, param: Param, target: usize) {
    if let Some(from) = choices.iter().position(|(own, _)| *own == param)
        && target < choices.len()
    {
        let entry = choices.remove(from);
        choices.insert(target, entry);
    }
}

#[component]
pub fn BenchEditor(is_open: RwSignal<bool>) -> impl IntoView {
    let ctx = use_ctx();
    let draft = Draft::new(&ctx.bench.get_untracked());
    let layout = Memo::new(move |_| draft.layout());
    let count = move || layout.with(|layout| layout.params().count());
    let problem = RwSignal::new(None::<String>);
    let is_busy = RwSignal::new(false);
    let save = move |_| {
        is_busy.set(true);
        problem.set(None);
        leptos::task::spawn_local(async move {
            let result = save_bench(ctx, layout.get_untracked()).await;
            // The page may be gone by now.
            let _ = is_busy.try_set(false);
            match result {
                Ok(()) => {
                    is_open.try_set(false);
                }
                Err(why) => {
                    problem.try_set(Some(why));
                }
            }
        });
    };
    let everything = move |_| {
        for (unit, choices) in draft.units.get_untracked() {
            choices.set(unit.params().map(|param| (param, true)).collect());
        }
        draft.units.update(|units| units.sort_by_key(|(unit, _)| *unit));
    };
    let place = "Saved in bench.kdl next to the mission file, for every screen.";
    let group = move |(unit, choices)| view! { <UnitChoices unit=unit choices=choices draft=draft/> };
    view! {
        <section class="card bench-editor" aria-label="Choose what the Bench page shows">
            <header>
                <div class="grow">
                    <h2>"Choose what is shown"</h2>
                    <p class="muted">
                        "Drag a parameter to move it. Hidden ones are still received, checked and recorded, and they \
                        appear by themselves while they are out of limits."
                    </p>
                </div>
            </header>
            <div class="map">
                <For each=move || draft.units.get() key=|(unit, _)| *unit children=group/>
            </div>
            {move || problem.get().map(|why| view! { <p class="banner" role="alert">{icon("warn")}{why}</p> })}
            <footer>
                <div class="grow">
                    <b class="num">{move || format!("{} of {} shown", count(), Param::all().count())}</b>
                    <small class="muted">{place}</small>
                </div>
                <button type="button" class="link" on:click=everything>"Show everything"</button>
                <button type="button" class="link" on:click=move |_| draft.set_all(false)>"Hide everything"</button>
                <button type="button" class="btn" on:click=move |_| is_open.set(false)>"Cancel"</button>
                <button type="button" class="btn solid" disabled=move || is_busy.get() || count() == 0 on:click=save>
                    "Save"
                </button>
            </footer>
        </section>
    }
}

#[component]
fn UnitChoices(unit: Unit, choices: RwSignal<Vec<Choice>>, draft: Draft) -> impl IntoView {
    let shown = move || choices.with(|all| all.iter().filter(|(_, is_on)| *is_on).count());
    let all = move || choices.with(Vec::len);
    let toggle_all = move |_| {
        let is_on = shown() == 0;
        choices.update(|all| all.iter_mut().for_each(|(_, shown)| *shown = is_on));
    };
    view! {
        <div class="map-group">
            <div class="map-title">
                <b>{unit.name}</b>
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
fn ChoiceTile(param: Param, choices: RwSignal<Vec<Choice>>, draft: Draft) -> impl IntoView {
    let is_on = move || choices.with(|all| all.iter().any(|(own, is_on)| *own == param && *is_on));
    let place = move || choices.with_untracked(|all| all.iter().position(|(own, _)| *own == param));
    let toggle = move |_| {
        choices.update(|all| all.iter_mut().filter(|(own, _)| *own == param).for_each(|(_, is_on)| *is_on = !*is_on));
    };
    // Only within its own unit.
    let is_target = move || draft.dragged.get().is_some_and(|other| other != param && other.app.unit == param.app.unit);
    let drag_over = move |e: leptos::ev::DragEvent| {
        if is_target() {
            e.prevent_default();
        }
    };
    let drop_here = move |e: leptos::ev::DragEvent| {
        if let (true, Some(other), Some(target)) = (is_target(), draft.dragged.get_untracked(), place()) {
            e.prevent_default();
            choices.update(|all| move_to(all, other, target));
        }
        draft.dragged.set(None);
    };
    let keydown = move |e: leptos::ev::KeyboardEvent| {
        let step = match e.key().as_str() {
            "ArrowLeft" | "ArrowUp" => -1,
            "ArrowRight" | "ArrowDown" => 1,
            _ => return,
        };
        if let Some(target) = place().and_then(|at| at.checked_add_signed(step)).filter(|_| e.shift_key()) {
            e.prevent_default();
            choices.update(|all| move_to(all, param, target));
            // It was taken out and put in again.
            request_animation_frame(move || browser::focus(&format!("[data-param=\"{}\"]", param.path())));
        }
    };
    view! {
        <button
            type="button"
            class="tile choice"
            class:off=move || !is_on()
            class:dragged=move || draft.dragged.get() == Some(param)
            data-param=param.path()
            role="checkbox"
            aria-checked=move || is_on().to_string()
            title=format!("{}. Shift and an arrow key moves it", param.path())
            draggable="true"
            on:click=toggle
            on:keydown=keydown
            on:dragstart=move |_| draft.dragged.set(Some(param))
            on:dragend=move |_| draft.dragged.set(None)
            on:dragover=drag_over
            on:drop=drop_here
        >
            <span>{param.name}</span>
            <small class="mono">{param.id}</small>
            <i class="box" class:on=is_on>{icon("ok")}</i>
        </button>
    }
}

#[cfg(test)]
mod tests {
    use firstbeep_core::mission::demo::{params, units};

    use super::*;

    #[test]
    fn a_draft_keeps_the_order_and_offers_the_rest() {
        let layout = Layout(vec![(units::OBC, vec![params::MODE]), (units::EPS, vec![params::BUS_I, params::BUS_V])]);
        let draft = Draft::new(&layout);
        assert_eq!(draft.layout(), layout);
        let units = draft.units.get_untracked();
        assert_eq!((units.len(), units[0].0, units[1].0), (Unit::all().count(), units::OBC, units::EPS));
        units[1].1.update(|all| move_to(all, params::BUS_V, 0));
        assert_eq!(draft.layout().of(units::EPS), [params::BUS_V, params::BUS_I]);
        // A place that does not exist changes nothing.
        units[1].1.update(|all| move_to(all, params::BUS_V, 999));
        assert_eq!(draft.layout().of(units::EPS), [params::BUS_V, params::BUS_I]);
        draft.set_all(false);
        assert!(draft.layout().0.is_empty());
    }
}
