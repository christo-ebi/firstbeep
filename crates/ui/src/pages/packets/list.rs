use firstbeep_core::ground::{Packet, direction_label};
use firstbeep_core::mission::messages::address;
use firstbeep_core::mission::{App, Param, Subsystem, packets};
use leptos::prelude::*;
use leptos_router::hooks::use_query_map;

use super::gap::GapReport;
use super::inspector::Inspector;
use super::live::{Filter, ListState, MOST_WAITING};
use crate::components::{Choice, ScopePills, TimeLink, icon};
use crate::state::use_ctx;

#[component]
pub fn PacketPanel(#[prop(into)] subsystem: Signal<Option<Subsystem>>) -> impl IntoView {
    let state = ListState::new(use_ctx(), subsystem);
    let shown = Memo::new(move |_| state.chosen.get().filter(|_| state.gap.with(Option::is_none)));
    let query = use_query_map();
    Effect::new(move |_| {
        if let Some(id) = query.with(|q| q.get("id")).and_then(|id| id.parse().ok()) {
            state.open(id);
        }
    });
    let around = Callback::new(move |packet: Packet| state.show_packet(packet, Filter::All));
    // The details follow one frame after the list, so that neither has to wait
    // for the other.
    let detailed = RwSignal::new(None::<Packet>);
    let comes_from = StoredValue::new("");
    Effect::new(move |_| {
        let packet = shown.get();
        let id = |packet: &Option<Packet>| packet.as_ref().map(|packet| packet.id);
        request_animation_frame(move || {
            let Some(now) = detailed.try_get_untracked() else { return };
            if now != packet {
                // Older ones come from below, as they do in the list.
                comes_from.set_value(match now {
                    None => "",
                    Some(_) if id(&packet) < id(&now) => "from-below",
                    Some(_) => "from-above",
                });
                detailed.set(packet);
            }
        });
    });
    let details = move || match state.gap.get() {
        Some(gap) => Some(view! { <GapReport gap=gap on_open=around/> }.into_any()),
        None => detailed.get().map(|packet| {
            view! { <Inspector packet=packet on_around=around comes_from=comes_from.get_value()/> }.into_any()
        }),
    };
    view! {
        <PacketFilters state=state subsystem=subsystem/>
        <Show when=move || state.is_gone.get()>
            <p class="damage-note gap">
                {icon("alarm")}"That packet is no longer stored. These are the latest ones."
            </p>
        </Show>
        <div class="split packets"><PacketTable state=state shown=shown/>{details}</div>
    }
}

#[component]
fn PacketFilters(state: ListState, subsystem: Signal<Option<Subsystem>>) -> impl IntoView {
    let choice = move |(filter, label): (Filter, &'static str)| {
        let is_on = Signal::derive(move || state.filter.get() == filter);
        let choose = move || state.set_filter(filter);
        view! { <Choice is_on=is_on on_choose=choose>{label}</Choice> }
    };
    let label = move || {
        let (symbol, text) = if state.is_paused.get() { ("play", "Resume") } else { ("pause", "Pause") };
        view! { {icon(symbol)}{text} }
    };
    let waiting = move || match state.waiting.get() {
        0 => String::new(),
        1 => "1 new packet".to_string(),
        count if count > MOST_WAITING => format!("{MOST_WAITING}+ new packets"),
        count => format!("{count} new packets"),
    };
    // Without a checksum there is nothing to filter by.
    let can_check = packets().capabilities().telemetry_checksum;
    // Most links carry only what the mission file names. Once offered, a filter stays.
    let ctx = use_ctx();
    let has_unknown = Memo::new(move |before: Option<&bool>| {
        ctx.now.track();
        before == Some(&true) || ctx.peek(|ground| ground.packets.iter().any(|packet| packet.is_foreign))
    });
    let filters = Filter::ALL.map(|(filter, label)| {
        let is_offered = move || match filter {
            Filter::Damaged => can_check,
            Filter::Known | Filter::Unknown => has_unknown.get() && subsystem.get().is_none(),
            _ => true,
        };
        view! { <Show when=is_offered>{choice((filter, label))}</Show> }
    });
    view! {
        <div class="filters">
            <div class="pills" role="group" aria-label="Packet type">{filters.into_iter().collect_view()}</div>
            <ScopePills chosen=state.chosen_scope subsystem=subsystem/>
            <div class="list-buttons">
                <button
                    type="button"
                    class="btn waiting"
                    class:none=move || state.waiting.get() == 0
                    on:click=move |_| state.catch_up()
                >
                    {icon("up")}{waiting}
                </button>
                <button type="button" class="btn" on:click=move |_| state.toggle_pause()>{label}</button>
            </div>
        </div>
    }
}

#[component]
fn PacketTable(state: ListState, shown: Memo<Option<Packet>>) -> impl IntoView {
    let rows = state.rows;
    // Last packet before the gap: the gap shows as a line above it.
    let beside = Memo::new(move |_| {
        let gap = state.gap.with(|g| g.as_ref().map(|g| g.id))?;
        rows.with(|r| r.iter().find(|p| p.id < gap).map(|p| p.id))
    });
    let row = move |packet: Packet| {
        let id = packet.id;
        let is_shown = move || shown.with(|s| s.as_ref().is_some_and(|s| s.id == id));
        let (kind, name, size) = (kind_of(&packet), packet.name.clone(), packet.bytes.len());
        let mark = if packet.is_damaged() {
            Some(view! { " "<span class="chip bad">{icon("broken")}"Damaged"</span> }.into_any())
        } else if packet.is_foreign {
            Some(view! { " "<span class="chip">"Not in mission file"</span> }.into_any())
        } else {
            None
        };
        let app = packet.app.map(|app| view! { {app.label()}<small class="mono">{address(app)}</small> });
        let time = packet_param(&packet).map(|param| view! { <TimeLink t=packet.t param=param/> });
        view! {
            <tr
                class="go"
                data-id=id
                class:beside=move || beside.get() == Some(id)
                class:on=is_shown
                on:click=move |_| state.choose(packet.clone())
            >
                <td class="num muted">{time}</td>
                <td class="mono">{kind}</td>
                <td class="mono">{app}</td>
                <td><button type="button" class="row-link">{name}</button>{mark}</td>
                <td class="r num muted hide-s">{size}</td>
            </tr>
        }
    };
    view! {
        <div
            class="card flush"
            on:pointerenter=move |_| state.is_pointed_at.set(true)
            on:pointerleave=move |_| state.is_pointed_at.set(false)
        >
            <div class="scroll">
                <table class="grid">
                    <thead>
                        <tr>
                            <th>"Time"</th>
                            <th>"Type"</th>
                            <th>"App"</th>
                            <th>"Contents"</th>
                            <th class="r hide-s">"Bytes"</th>
                        </tr>
                    </thead>
                    <tbody><For each=move || rows.get() key=|packet| packet.id children=row/></tbody>
                </table>
                <div class="new-rows" aria-hidden="true"></div>
                <Show when=move || rows.with(Vec::is_empty)>
                    <p class="empty">"No packets of this type yet."</p>
                </Show>
            </div>
        </div>
    }
}

/// Name of the message in the packet standard.
fn kind_of(packet: &Packet) -> String {
    match &packet.key {
        Some(key) => packets().label(key),
        None if packet.is_foreign => direction_label(packet.direction).into(),
        None => format!("{} ?", direction_label(packet.direction)),
    }
}

/// Parameter that goes with a packet: what the command changes, or the leading
/// value of its app.
pub fn packet_param(packet: &Packet) -> Option<Param> {
    let command = firstbeep_core::mission::Command::by_path(&packet.name).filter(|_| packet.is_command());
    command.map(|c| c.shows).or(packet.app.map(App::hero)).or(Param::all().next())
}
