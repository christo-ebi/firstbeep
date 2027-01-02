//! The Bench page: cards that people choose and arrange.
//!
//! - `grid`: the cards, as they are or while they are arranged
//! - `map`: the card with the coloured tiles
//! - `watch`: beside the cards, what needs attention. It is always there
//! - `editing`: choosing and arranging

mod editing;
mod grid;
mod map;
mod watch;

use firstbeep_core::mission::{Health, Origin, Param, Subsystem, mission};
use leptos::prelude::*;

use crate::components::icon;
use crate::state::{Topic, may_change, use_ctx};
use editing::{Draft, EditBar, Editor};
use grid::{Grid, Item};
use watch::{LatestEvents, WatchList};

/// The whole bench at a glance.
#[component]
pub fn BenchPage() -> impl IntoView {
    let ctx = use_ctx();
    let draft = Draft::new();
    draft.drag.listen();
    let can_edit = Memo::new(move |_| ctx.link.with(may_change));
    let items = Memo::new(move |_| match draft.is_on.get() {
        true => draft.items.get(),
        false => ctx.bench.with(|layout| Item::numbered(&layout.cards)),
    });
    let tiles = Memo::new(move |_| match draft.is_on.get() {
        true => draft.tiles.get(),
        false => ctx.bench.with(|layout| layout.tiles.clone()),
    });
    view! {
        <div class="page" class:arranging=move || draft.is_on.get()>
            <header class="page-head with-action">
                <Heading/>
                <Show when=move || can_edit.get() && !draft.is_on.get()>
                    <button
                        type="button"
                        class="btn"
                        on:click=move |_| ctx.bench.with_untracked(|layout| draft.begin(layout))
                    >
                        {icon("settings")}"Customize"
                    </button>
                </Show>
            </header>
            <div class="cols">
                <div class="main-col">
                    <Grid items=items tiles=tiles draft=draft/>
                    <Show when=move || draft.is_on.get()><EditBar draft=draft/></Show>
                </div>
                <aside class="side-col"><WatchList/><LatestEvents/></aside>
            </div>
            <Show when=move || draft.is_on.get()><Editor draft=draft/></Show>
        </div>
    }
}

/// What the spacecraft is, and how much of it is shown.
#[component]
fn Heading() -> impl IntoView {
    let ctx = use_ctx();
    let connected = Subsystem::all().filter(|subsystem| subsystem.origin != Origin::Absent).count();
    let silent = ctx.memo(Topic::Values, |ground| {
        let is_silent = |subsystem: &Subsystem| {
            subsystem.origin != Origin::Absent && ground.subsystem_health(*subsystem) == Health::Stale
        };
        Subsystem::all().filter(is_silent).count()
    });
    let text = move || {
        let quiet = if silent.get() > 0 { format!(", {} silent", silent.get()) } else { String::new() };
        let subsystems = format!("{connected} of {} subsystems connected{quiet}.", Subsystem::all().count());
        let (shown, all) = (ctx.bench.with(|layout| layout.params().count()), Param::all().count());
        match (ctx.bench.with(|layout| layout.has_tiles()), shown == all) {
            (false, _) => subsystems,
            (true, true) => format!("{subsystems} Every parameter on the bench, grouped by subsystem."),
            (true, false) => format!("{subsystems} Showing {shown} of {all} parameters."),
        }
    };
    view! {
        <div class="grow">
            <h1>{mission().name}</h1>
            {(!mission().about.is_empty()).then(|| view! { <p class="about">{mission().about}</p> })}
            <p>{text}</p>
        </div>
    }
}
