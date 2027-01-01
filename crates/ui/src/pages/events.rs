use firstbeep_core::format;
use firstbeep_core::run::{Action, Alert};
use leptos::prelude::*;

use crate::components::{EventPanel, PageHead, icon};
use crate::state::use_ctx;

#[component]
pub fn EventsPage() -> impl IntoView {
    view! {
        <div class="page">
            <PageHead title="Events" text="Reports from the subsystems, and limit checks made on the ground."/>
            <AlertCard/>
            <EventPanel subsystem=None/>
        </div>
    }
}

/// Standing alerts, with a way to remove them.
#[component]
fn AlertCard() -> impl IntoView {
    let alerts = use_ctx().desk.alerts;
    let rows = move || alerts.get().into_iter().map(|alert| view! { <AlertRow alert=alert/> }).collect_view();
    view! {
        <section class="card flush">
            <header class="card-head">
                <h2>"Your alerts"</h2>
                <small class="faint">"Checked by the server on every sample, for everyone"</small>
            </header>
            <ul>{rows}</ul>
            <Show when=move || alerts.with(Vec::is_empty)>
                <p class="empty">"No alerts set. Type “alert BUS_V < 27” in the command box to add one."</p>
            </Show>
        </section>
    }
}

#[component]
fn AlertRow(alert: Alert) -> impl IntoView {
    let ctx = use_ctx();
    let condition = alert.condition;
    let value = ctx.live_value(condition.param);
    let raised = alert.raised.map_or("Not raised yet".into(), |t| format!("Last raised {} UTC", format::clock(t)));
    let (class, symbol, state) =
        if alert.is_active { ("chip warn", "warn", "Active") } else { ("chip", "events", "Watching") };
    let source = condition.source();
    let remove = move |_| ctx.runs.act(Action::RemoveAlert(source.clone()));
    view! {
        <li class="alert-row">
            <span class=class>{icon(symbol)}{state}</span>
            <span class="grow">{condition.text()}<small class="faint">{raised}</small></span>
            <b class="num">{move || condition.param.text(value.get())}</b>
            <button
                type="button"
                class="icon-btn small"
                disabled=move || ctx.view_only().is_some()
                aria-label=format!("Remove alert: {}", condition.text())
                on:click=remove
            >
                {icon("close")}
            </button>
        </li>
    }
}
