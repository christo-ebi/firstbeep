mod editor;
mod map;
mod watch;

use firstbeep_core::mission::{Origin, Param, Subsystem, mission};
use leptos::prelude::*;

use crate::components::{HealthChip, Spark, icon, subsystem_href};
use crate::folder::in_folder;
use crate::state::{Topic, may_change, use_ctx};
use editor::BenchEditor;
use map::HealthMap;
use watch::{LatestEvents, WatchList};

/// The whole bench at a glance.
#[component]
pub fn BenchPage() -> impl IntoView {
    let ctx = use_ctx();
    let connected = Subsystem::all().filter(|subsystem| subsystem.origin != Origin::Absent).count();
    let subsystems = format!("{connected} of {} subsystems connected.", Subsystem::all().count());
    let text = move || {
        let (shown, all) = (ctx.bench.with(|layout| layout.params().count()), Param::all().count());
        match shown == all {
            true => format!("{subsystems} Every parameter on the bench, grouped by subsystem."),
            false => format!("{subsystems} Showing {shown} of {all} parameters."),
        }
    };
    let is_editing = RwSignal::new(false);
    let can_edit = Memo::new(move |_| ctx.link.with(may_change));
    view! {
        <div class="page">
            <header class="page-head with-action">
                <div class="grow">
                    <h1>{mission().name}</h1>
                    {(!mission().about.is_empty()).then(|| view! { <p class="about">{mission().about}</p> })}
                    <p>{text}</p>
                </div>
                <Show when=move || can_edit.get() && !is_editing.get()>
                    <button type="button" class="btn" on:click=move |_| is_editing.set(true)>
                        {icon("settings")}"Customize"
                    </button>
                </Show>
            </header>
            <div class="cols">
                <div class="main-col">
                    <Show when=move || is_editing.get() fallback=|| view! { <HealthMap/><Cards/> }>
                        <BenchEditor is_open=is_editing/>
                    </Show>
                </div>
                <aside class="side-col"><WatchList/><LatestEvents/></aside>
            </div>
        </div>
    }
}

/// A card for each chosen subsystem.
#[component]
fn Cards() -> impl IntoView {
    let ctx = use_ctx();
    let cards = Memo::new(move |_| ctx.bench.with(|layout| layout.cards.clone()));
    let card = |param| view! { <SubsystemCard param=param/> };
    view! {
        <Show when=move || cards.with(|all| !all.is_empty())>
            <h2>"Subsystems"</h2>
            <div class="cards">
                <For each=move || cards.get() key=|param| *param children=card/>
            </div>
        </Show>
    }
}

/// How a subsystem is, and one of its values.
#[component]
fn SubsystemCard(param: Param) -> impl IntoView {
    let ctx = use_ctx();
    let subsystem = param.app.subsystem;
    let value = ctx.live_value(param);
    let health = ctx.memo(Topic::Values, move |ground| ground.subsystem_health(subsystem));
    view! {
        <a href=in_folder(&subsystem_href(subsystem)) class="card subsystem-card">
            <div class="row"><b>{subsystem.name}</b><HealthChip health=health/></div>
            <p class="mono faint">{format!("{} · {}", subsystem.key, subsystem.origin.label())}</p>
            <div class="row end">
                <div>
                    <span class="muted">{param.name}</span>
                    <strong>{move || param.text(value.get())}</strong>
                </div>
                <Spark param=param/>
            </div>
        </a>
    }
}
