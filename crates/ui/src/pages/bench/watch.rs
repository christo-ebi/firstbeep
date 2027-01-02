//! Beside the map: what needs attention, and the latest events.

use firstbeep_core::ground::Ground;
use firstbeep_core::mission::{Health, Origin, Param};
use leptos::prelude::*;

use crate::components::{EventRow, health_class, param_href};
use crate::folder::in_folder;
use crate::state::{Topic, use_ctx};

const ROWS_IN_WATCH_LIST: usize = 5;
const LATEST_EVENTS: usize = 6;

#[derive(Clone, Copy, PartialEq)]
enum Watch {
    OutOfLimits,
    NearLimit,
    Stale,
}

impl Watch {
    const ALL: [(Watch, &str); 3] =
        [(Watch::OutOfLimits, "Out of limits"), (Watch::NearLimit, "Near limit"), (Watch::Stale, "Stale")];

    fn params(self, ground: &Ground) -> Vec<Param> {
        let closeness = |param: &Param| param.closeness(ground.history.latest(*param));
        let fits = |param: &Param| match (self, ground.health.of(*param)) {
            (Watch::OutOfLimits, health) => matches!(health, Health::Warning | Health::Alarm),
            (Watch::NearLimit, health) => health == Health::Nominal && closeness(param).is_some(),
            (Watch::Stale, health) => health == Health::Stale,
        };
        let mut params: Vec<Param> = Param::all().filter(fits).collect();
        if self == Watch::NearLimit {
            let rank = |param: &Param| closeness(param).unwrap_or(0.0);
            params.sort_by(|a, b| rank(b).total_cmp(&rank(a)));
        }
        params.truncate(ROWS_IN_WATCH_LIST);
        params
    }
}

/// The parameters that need attention first.
#[component]
pub fn WatchList() -> impl IntoView {
    let ctx = use_ctx();
    let watch = RwSignal::new(Watch::OutOfLimits);
    let params = ctx.memo(Topic::Values, move |ground| watch.get().params(ground));
    let tab = |(kind, label): (Watch, &'static str)| {
        view! {
            <button
                type="button"
                role="tab"
                aria-selected=move || (watch.get() == kind).to_string()
                class:on=move || watch.get() == kind
                on:click=move |_| watch.set(kind)
            >
                {label}
            </button>
        }
    };
    let is_silent = |ground: &Ground, param: &Param| {
        param.app.subsystem.origin != Origin::Absent && ground.health.of(*param) == Health::Stale
    };
    let silent = ctx.memo(Topic::Values, move |ground| Param::all().filter(|param| is_silent(ground, param)).count());
    let nothing = move || match watch.get() {
        // Of what does not arrive, nobody knows.
        Watch::OutOfLimits => match silent.get() {
            0 => "Everything is within limits.".to_string(),
            1 => "Nothing known is out of limits. 1 value is stale.".into(),
            stale => format!("Nothing known is out of limits. {stale} values are stale."),
        },
        Watch::NearLimit | Watch::Stale => "Nothing here right now.".into(),
    };
    view! {
        <section>
            <div class="tabs small" role="tablist">{Watch::ALL.map(tab).into_iter().collect_view()}</div>
            <div class="card flush watch">
                <For
                    each=move || params.get()
                    key=|param| *param
                    children=|param| view! { <WatchRow param=param/> }
                />
                <Show when=move || params.with(Vec::is_empty)><p class="empty">{nothing}</p></Show>
            </div>
        </section>
    }
}

#[component]
fn WatchRow(param: Param) -> impl IntoView {
    let ctx = use_ctx();
    let value = ctx.last_value(param);
    let health = ctx.memo(Topic::Values, move |ground| ground.health.of(param));
    let note = move || match param.closeness(value.get()) {
        Some(c) if health.get() == Health::Nominal => format!("{:.0}% of the way to a limit", c * 100.0),
        _ => health.get().label().to_string(),
    };
    view! {
        <a href=in_folder(&param_href(param)) class="watch-row">
            <span>
                <b>{param.name}</b><small class="mono">{format!("{} · {}", param.app.label(), param.id)}</small>
            </span>
            <span class="r">
                <b class="num">{move || param.text(value.get())}</b>
                <small class=move || format!("{}-text", health_class(health.get()))>{note}</small>
            </span>
        </a>
    }
}

#[component]
pub fn LatestEvents() -> impl IntoView {
    let events = use_ctx()
        .memo(Topic::Activity, |ground| ground.events.iter().rev().take(LATEST_EVENTS).cloned().collect::<Vec<_>>());
    view! {
        <section>
            <div class="row"><h2>"Latest events"</h2><a href=in_folder("/events") class="link">"See all"</a></div>
            <div class="card flush">
                <ul class="events tight">
                    <For each=move || events.get() key=|e| e.id children=|e| view! { <EventRow event=e/> }/>
                </ul>
            </div>
        </section>
    }
}
