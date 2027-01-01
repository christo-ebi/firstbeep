use firstbeep_core::ground::{Event, EventKind};
use firstbeep_core::mission::messages::{address, profile};
use firstbeep_core::mission::{App, Scope, Subsystem};
use firstbeep_core::proto::Severity;
use leptos::prelude::*;

use super::{Choice, EventTime, Help, ScopePills, SearchField, icon, matches, scope_of};
use crate::state::{Topic, use_ctx};

/// Name of a severity in the stylesheet.
pub fn severity_class(severity: Severity) -> &'static str {
    match severity {
        Severity::Info => "info",
        Severity::Low => "low",
        Severity::Medium => "warn",
        Severity::High => "alarm",
    }
}

/// Symbol of an event in lists and on charts. The ground's checks have shapes of
/// their own.
pub fn event_symbol(kind: EventKind) -> &'static str {
    match (kind.from_ground, kind.level) {
        (false, Severity::High) => "alarm",
        (false, Severity::Medium) => "warn",
        (false, Severity::Low) => "ring",
        (false, Severity::Info) => "dot",
        (true, Severity::High) => "diamond-full",
        (true, Severity::Medium) => "diamond",
        (true, Severity::Low | Severity::Info) => "ok",
    }
}

#[component]
pub fn EventRow(event: Event) -> impl IntoView {
    let symbol = event_symbol(EventKind::of(&event));
    let app = event.app;
    let subsystem = app.map_or("?".into(), App::label);
    let about = app.map_or("Unknown source".into(), |app| format!("{}, {}", app.name, address(app)));
    view! {
        <li class="event">
            <EventTime t=event.t param=event.param/>
            <span
                class=format!("chip {}", severity_class(event.severity))
                class:named=event.label != event.severity.label()
                class:outline=event.from_ground
            >
                {icon(symbol)}{event.label}
            </span>
            <span class="subsystem mono" title=about>{subsystem}</span>
            <span class="grow">{event.text}</span>
            <small class="faint">{if event.from_ground { "Ground check" } else { "On board" }}</small>
        </li>
    }
}

/// All events, with filters. On a subsystem page, only those of its apps.
#[component]
pub fn EventPanel(#[prop(into)] subsystem: Signal<Option<Subsystem>>) -> impl IntoView {
    let ctx = use_ctx();
    let picked = RwSignal::new(None::<EventKind>);
    let search = RwSignal::new(String::new());
    let chosen = RwSignal::new(Scope::default());
    let scope = scope_of(subsystem, chosen);
    let all = ctx.memo(Topic::Activity, move |ground| {
        let scope = scope.get();
        let is_all = scope == Scope::default();
        let fits = |e: &&Event| e.app.map_or(is_all, |app| scope.includes(app));
        ground.events.iter().rev().filter(fits).cloned().collect::<Vec<_>>()
    });
    let shown = Memo::new(move |_| {
        let fits = |e: &Event| {
            picked.get().is_none_or(|kind| kind == EventKind::of(e)) && {
                let from = e.app.map_or("Unknown source".into(), |a| format!("{} {}", a.label(), a.name));
                matches(&search.get(), &format!("{} {} {from}", e.text, e.label))
            }
        };
        all.get().into_iter().filter(fits).collect::<Vec<_>>()
    });
    view! {
        <div class="card flush">
            <header class="event-filters">
                <div class="places">
                    <SearchField text=search label="Search events"/>
                    <ScopePills chosen=chosen subsystem=subsystem/>
                </div>
                <SeverityFilters picked=picked all=all/>
            </header>
            <ul class="events">
                <For each=move || shown.get() key=|e| e.id children=|e| view! { <EventRow event=e/> }/>
            </ul>
            <Show when=move || shown.with(Vec::is_empty)>
                <p class="empty">"No events match these filters."</p>
            </Show>
        </div>
    }
}

/// The severity buttons with their counts: what subsystems sent, and what the ground
/// checked.
#[component]
fn SeverityFilters(picked: RwSignal<Option<EventKind>>, all: Memo<Vec<Event>>) -> impl IntoView {
    let button = move |pick: Option<EventKind>| {
        let is_on = Signal::derive(move || picked.get() == pick);
        let count = Memo::new(move |_| {
            all.with(|a| a.iter().filter(|e| pick.is_none_or(|kind| kind == EventKind::of(e))).count())
        });
        let dot = pick.map(|pick| {
            let class = format!("level {}-text", severity_class(pick.level));
            view! { <i class=class class:outline=pick.from_ground></i> }
        });
        view! {
            <Choice is_on=is_on on_choose=move || picked.set(pick)>
                {dot}{pick.map_or("All", EventKind::name)}" "<em>{count}</em>
            </Choice>
        }
    };
    let group = move |name: &'static str, kinds: Vec<EventKind>| {
        let buttons = kinds.into_iter().map(|kind| button(Some(kind))).collect_view();
        view! { <div class="pills" role="group" aria-label=name><span class="group-name">{name}</span>{buttons}</div> }
    };
    view! {
        <div class="ranks">
            <div class="levels" role="group" aria-label="Severity">
                <div class="pills">{button(None)}</div>
                {group("On board", EventKind::from_subsystems())}
                {group("Ground checks", EventKind::ground_checks())}
            </div>
            <EventsHelp/>
        </div>
    }
}

/// How the standard in use says how serious an event is.
#[component]
fn EventsHelp() -> impl IntoView {
    let row = |(name, text): &(&'static str, &'static str)| view! { <p><b>{*name}</b>{*text}</p> };
    view! {
        <Help id="help-events" title="How events are ranked">
            {profile().events_help().iter().map(row).collect_view()}
            <p>
                <b>"Alarm, Warning, Recovered. "</b>
                "Limit checks made by this ground system, not sent by the spacecraft. Their labels are outlined. \
                 Recovered means a value is back within its limits, or telemetry has returned."
            </p>
        </Help>
    }
}
