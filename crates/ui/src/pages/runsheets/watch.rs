use firstbeep_core::ground::Effect as CommandEffect;
use firstbeep_core::language::Runsheet;
use firstbeep_core::mission::{Command, Param, Subsystem};
use leptos::html::Div;
use leptos::prelude::*;

use crate::components::{EventRow, SearchField, TickRow, health_class, icon, matches, param_href, place_popover};
use crate::folder::in_folder;
use crate::state::{Topic, use_ctx};

const MAX_TILES: usize = 12;
const IDEAS_SHOWN: usize = 4;
const EVENTS_SHOWN: usize = 4;
/// Seconds for which a change is pointed out.
const NEWS: f64 = 6.0;
/// Seconds after which a drift says little about a command.
const LONG_AFTER: f64 = 30.0;

/// Subsystems that a runsheet has to do with, from its tiles and commands.
fn subsystems_of(sheet: &Runsheet) -> Vec<Subsystem> {
    let commands = sheet.lines.iter().filter_map(|line| Command::by_path(line.split_whitespace().next()?));
    let mut subsystems: Vec<Subsystem> =
        sheet.watch.iter().map(|p| p.app.subsystem).chain(commands.map(|c| c.app.subsystem)).collect();
    subsystems.sort_unstable();
    subsystems.dedup();
    subsystems
}

/// Telemetry tiles and live events for the open runsheet.
#[component]
pub fn WatchPanel(id: u32) -> impl IntoView {
    let ctx = use_ctx();
    let sheet = Memo::new(move |_| ctx.sheets.get(id));
    let tiles = Memo::new(move |_| sheet.with(|s| s.as_ref().map(|s| s.watch.clone())).unwrap_or_default());
    let toggle = Callback::new(move |param: Param| {
        ctx.sheets.edit(id, |sheet| match sheet.watch.iter().position(|p| *p == param) {
            Some(at) => drop(sheet.watch.remove(at)),
            None if sheet.watch.len() < MAX_TILES => sheet.watch.push(param),
            None => {}
        });
    });
    let ideas = move || {
        let mut ideas = sheet.with(|s| s.as_ref().map(Runsheet::suggested)).unwrap_or_default();
        ideas.truncate(IDEAS_SHOWN);
        let idea = |param: Param| {
            view! {
                <button
                    type="button"
                    class="idea-chip"
                    title="Suggested by the lines in this runsheet"
                    on:click=move |_| toggle.run(param)
                >
                    {icon("plus")}{param.name}
                </button>
            }
        };
        ideas.into_iter().map(idea).collect_view()
    };
    let nothing = || {
        view! {
            <p class="muted">"Add a parameter to see its value here as soon as a command changes it."</p>
        }
    };
    view! {
        <section class="watch-panel" aria-label="Live telemetry and events">
            <div class="row">
                <h3>"Telemetry"</h3><span class="ideas">{ideas}<TilePicker tiles=tiles on_toggle=toggle/></span>
            </div>
            <Show when=move || tiles.with(|t| !t.is_empty()) fallback=nothing>
                <div class="wtiles">
                    <For
                        each=move || tiles.get()
                        key=|param| *param
                        children=move |param| view! { <ValueTile param=param on_remove=toggle/> }
                    />
                </div>
            </Show>
            <LiveEvents sheet=sheet/>
        </section>
    }
}

#[component]
fn TilePicker(tiles: Memo<Vec<Param>>, on_toggle: Callback<Param>) -> impl IntoView {
    let search = RwSignal::new(String::new());
    let popover = NodeRef::<Div>::new();
    let row = move |param: Param| {
        let is_on = Memo::new(move |_| tiles.with(|t| t.contains(&param)));
        let disabled = Signal::derive(move || !is_on.get() && tiles.with(|t| t.len() >= MAX_TILES));
        view! {
            <TickRow is_on=is_on on_toggle=move || on_toggle.run(param) disabled=disabled>
                <span class="grow">{param.name}</span><small class="mono">{param.path()}</small>
            </TickRow>
        }
    };
    let rows = move || {
        let search = search.get();
        Param::all().filter(|p| matches(&search, &p.search_text())).map(row).collect_view()
    };
    view! {
        <button
            type="button"
            class="btn"
            popovertarget="watch-pick"
            on:click=move |e| place_popover(&e, &popover)
        >
            "Add telemetry"
        </button>
        <div node_ref=popover id="watch-pick" popover="auto" class="pop picker-pop">
            <SearchField text=search label="Search all subsystems"/>
            <p class="pop-note">{move || format!("{} of {MAX_TILES} tiles", tiles.with(Vec::len))}</p>
            <div class="scroll">{rows}</div>
        </div>
    }
}

#[component]
fn LiveEvents(sheet: Memo<Option<Runsheet>>) -> impl IntoView {
    let subsystems = Memo::new(move |_| sheet.with(|s| s.as_ref().map(subsystems_of)).unwrap_or_default());
    let events = use_ctx().memo(Topic::Activity, move |ground| {
        let subsystems = subsystems.get();
        let ours = ground.events.iter().rev().filter(|e| e.app.is_some_and(|a| subsystems.contains(&a.subsystem)));
        ours.take(EVENTS_SHOWN).cloned().collect::<Vec<_>>()
    });
    let names = move || subsystems.get().iter().map(|subsystem| subsystem.key).collect::<Vec<_>>().join(", ");
    view! {
        <Show when=move || subsystems.with(|u| !u.is_empty())>
            <details class="live-events" open>
                <summary>"Events from "{names}</summary>
                <ul class="events">
                    <For each=move || events.get() key=|e| e.id children=|e| view! { <EventRow event=e/> }/>
                </ul>
                <Show when=move || events.with(Vec::is_empty)><p class="muted">"Nothing yet."</p></Show>
            </details>
        </Show>
    }
}

/// Live value with what changed since the latest commands to any subsystem.
#[component]
pub fn ValueTile(param: Param, #[prop(optional)] on_remove: Option<Callback<Param>>) -> impl IntoView {
    let ctx = use_ctx();
    let value = ctx.live_value(param);
    let health = ctx.memo(Topic::Values, move |ground| ground.health.of(param));
    let effect = ctx.memo(Topic::Everything, move |ground| ground.effect_on(param));
    let is_news = move || {
        let changed = effect.with(|e| e.as_ref().and_then(|e| Some(e.sent + e.after?)));
        changed.is_some_and(|t| ctx.now.get() - t < NEWS)
    };
    let remove = on_remove.map(|remove| {
        view! {
            <button
                type="button"
                class="icon-btn small"
                aria-label=format!("Stop watching {}", param.name)
                on:click=move |_| remove.run(param)
            >
                {icon("close")}
            </button>
        }
    });
    let caution = "Compares with the latest commands to any subsystem. This shows timing, not proof that a command caused \
                   the change.";
    view! {
        <div class=move || format!("wtile {}", health_class(health.get())) class:fresh=is_news>
            <span class="wname">
                <a href=in_folder(&param_href(param)) title="Open chart">{param.name}</a>
                <small class="mono">{param.app.label()}</small>
                {remove}
            </span>
            <strong class="num">{move || param.text(value.get())}</strong>
            <small title=caution>{move || describe(param, value.get(), effect.get())}</small>
        </div>
    }
}

/// What a value did since the last commands.
fn describe(param: Param, value: f64, effect: Option<CommandEffect>) -> String {
    if value.is_nan() {
        return "No data".into();
    }
    let Some(effect) = effect else { return "No command sent to any subsystem yet".into() };
    let command = format!("TC {}, {}", effect.count, effect.path);
    let Some(after) = effect.after else { return format!("No change since {command}") };
    let change = if param.is_number() {
        format!("{}{}", if value >= effect.from { "+" } else { "" }, param.text(value - effect.from))
    } else {
        format!("Was {}", param.number(effect.from))
    };
    if after > LONG_AFTER {
        return format!("{change} since {command}");
    }
    let others: Vec<String> = effect.also.iter().map(u16::to_string).collect();
    let also = if others.is_empty() { String::new() } else { format!(". Sent just before: TC {}", others.join(", ")) };
    format!("{change}, changed {:.0} s after {command}{also}", after.max(1.0))
}

#[cfg(test)]
mod tests {
    use firstbeep_core::mission::demo::params::{BUS_I, MODE};

    use super::*;

    #[test]
    fn tiles_tell_timing_and_never_claim_a_cause() {
        let effect = |after, also| {
            Some(CommandEffect {
                count: 51,
                path: "OBC.SET_MODE".into(),
                sent: 0.0,
                from: 1.0,
                after,
                furthest: 1.0,
                is_back: false,
                also,
            })
        };
        let mode = |e| describe(MODE, 0.0, e);
        assert_eq!(mode(effect(Some(2.6), vec![])), "Was NOMINAL, changed 3 s after TC 51, OBC.SET_MODE");
        assert_eq!(mode(effect(None, vec![])), "No change since TC 51, OBC.SET_MODE");
        assert_eq!(describe(BUS_I, 1.5, effect(Some(90.0), vec![])), "+0.50 A since TC 51, OBC.SET_MODE");
        assert!(mode(effect(Some(1.0), vec![49, 50])).ends_with(". Sent just before: TC 49, 50"));
    }
}
