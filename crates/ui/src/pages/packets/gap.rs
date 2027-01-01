use firstbeep_core::format;
use firstbeep_core::ground::{Gap, Packet};
use firstbeep_core::mission::messages::address;
use firstbeep_core::proto::PrimaryHeader;
use leptos::prelude::*;

use crate::components::{icon, param_at};
use crate::folder::in_folder;
use crate::state::{Topic, use_ctx};

/// A packet that never arrived has no bytes, so this shows how we know, and
/// what came just before and after.
#[component]
pub fn GapReport(gap: Gap, on_open: Callback<Packet>) -> impl IntoView {
    let ctx = use_ctx();
    let (id, app) = (gap.id, gap.app);
    // It may still be going on.
    let gap = ctx.memo(Topic::Packets, move |ground| ground.packets.gap(id).cloned().unwrap_or(gap.clone()));
    let beside = ctx.memo(Topic::Packets, move |ground| {
        let (before, after) = ground.packets.beside(&gap.get());
        (before.cloned(), after.cloned())
    });
    let title = move || if gap.with(|g| g.count.is_some()) { "Missing packet" } else { "Telemetry stopped" };
    let place = move || {
        let time = format::clock(gap.with(|g| g.t));
        format!("{}, {}, {time} UTC", app.label(), address(app))
    };
    let neighbours = move || {
        let (before, after) = beside.get();
        view! {
            {neighbour("Before", before, "No longer stored", on_open)}
            {neighbour("After", after, "Nothing yet", on_open)}
        }
    };
    view! {
        <div class="card inspector">
            <header>
                <div>
                    <h2>{title}</h2>
                    <p class="muted num">{place}</p>
                    <a href=move || in_folder(&param_at(app.hero(), gap.with(|g| g.t))) class="link">"Show on chart"</a>
                </div>
            </header>
            <p class="damage-note gap">{icon("alarm")}<span>{move || gap.with(explain)}</span></p>
            {neighbours}
        </div>
    }
}

fn explain(gap: &Gap) -> String {
    match (gap.count, gap.until) {
        (Some(count), _) => format!(
            "Sequence count {count} never arrived. It left no bytes to inspect, so look at what came before and after \
             it."
        ),
        (None, Some(until)) => format!(
            "Nothing arrived for {}, and no sequence count is missing. The subsystem or its link was down, or the app sent \
             nothing.",
            format::span(until - gap.t)
        ),
        (None, None) => {
            "Nothing has arrived since. The subsystem or its link is down, so this is not a single lost packet.".into()
        }
    }
}

fn neighbour(label: &'static str, packet: Option<Packet>, none: &'static str, on_open: Callback<Packet>) -> AnyView {
    let Some(packet) = packet else {
        return view! { <div class="kv"><span>{label}</span><b class="muted">{none}</b></div> }.into_any();
    };
    let count = PrimaryHeader::read(&packet.bytes).map_or(0, |header| header.count);
    let text = format!("{}, count {count}", format::clock_ms(packet.t));
    view! {
        <div class="kv">
            <span>{label}<small>{packet.name.clone()}</small></span>
            <button type="button" class="link num" on:click=move |_| on_open.run(packet.clone())>{text}</button>
        </div>
    }
    .into_any()
}
