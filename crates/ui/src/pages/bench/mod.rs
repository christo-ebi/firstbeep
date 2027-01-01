mod editor;
mod map;
mod watch;

use firstbeep_core::mission::{Origin, Param, Unit, mission};
use leptos::prelude::*;

use crate::components::{HealthChip, Spark, icon, unit_href};
use crate::folder::in_folder;
use crate::state::{Topic, may_change, use_ctx};
use editor::BenchEditor;
use map::HealthMap;
use watch::{LatestEvents, WatchList};

/// The whole bench at a glance.
#[component]
pub fn BenchPage() -> impl IntoView {
    let ctx = use_ctx();
    let connected = Unit::all().filter(|unit| unit.origin != Origin::Absent).count();
    let units = format!("{connected} of {} units connected.", Unit::all().count());
    let text = move || {
        let (shown, all) = (ctx.bench.with(|layout| layout.params().count()), Param::all().count());
        match shown == all {
            true => format!("{units} Every parameter on the bench, grouped by unit."),
            false => format!("{units} Showing {shown} of {all} parameters."),
        }
    };
    let is_editing = RwSignal::new(false);
    let can_edit = Memo::new(move |_| ctx.link.with(may_change));
    view! {
        <div class="page">
            <header class="page-head with-action">
                <div class="grow"><h1>{mission().name}</h1><p>{text}</p></div>
                <Show when=move || can_edit.get() && !is_editing.get()>
                    <button type="button" class="btn" on:click=move |_| is_editing.set(true)>
                        {icon("settings")}"Customize"
                    </button>
                </Show>
            </header>
            <div class="cols">
                <div class="main-col">
                    <Show when=move || is_editing.get() fallback=|| view! { <HealthMap/> }>
                        <BenchEditor is_open=is_editing/>
                    </Show>
                    <h2>"Units"</h2>
                    <div class="cards">{Unit::all().map(|unit| view! { <UnitCard unit=unit/> }).collect_view()}</div>
                </div>
                <aside class="side-col"><WatchList/><LatestEvents/></aside>
            </div>
        </div>
    }
}

#[component]
fn UnitCard(unit: Unit) -> impl IntoView {
    let ctx = use_ctx();
    let param = unit.hero;
    let value = ctx.live_value(param);
    let health = ctx.memo(Topic::Values, move |ground| ground.unit_health(unit));
    view! {
        <a href=in_folder(&unit_href(unit)) class="card unit-card">
            <div class="row"><b>{unit.name}</b><HealthChip health=health/></div>
            <p class="mono faint">{format!("{} · {}", unit.key, unit.origin.label())}</p>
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
