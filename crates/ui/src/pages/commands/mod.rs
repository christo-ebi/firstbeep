//! Commands: choose, send, and see what came of it.

mod catalogue;
mod form;
mod reports;
mod schedule;
mod sent;

use firstbeep_core::mission::{Command, Scope, Unit, capabilities};
use leptos::prelude::*;

use crate::components::{PageHead, scope_of};
use catalogue::Catalogue;
use form::CommandForm;
use reports::StatusReports;
use schedule::ScheduleCard;
use sent::SentTable;

#[component]
pub fn CommandsPage() -> impl IntoView {
    view! {
        <div class="page">
            <PageHead title="Commands" text="Choose a command, check the packet, and send it."/>
            <CommandPanel unit=None/>
        </div>
    }
}

/// On a unit page, only the commands of that unit.
#[component]
pub fn CommandPanel(#[prop(into)] unit: Signal<Option<Unit>>) -> impl IntoView {
    let chosen_scope = RwSignal::new(Scope::default());
    let scope = scope_of(unit, chosen_scope);
    let current = RwSignal::new(None::<Command>);
    view! {
        <div class="split">
            <Catalogue unit=unit chosen_scope=chosen_scope scope=scope current=current/>
            <div class="main-col">
                {move || current.get().map(|command| view! { <CommandForm command=command/> })}
                <StatusReports scope=scope/>
            </div>
        </div>
        <Show when=|| capabilities().schedule><ScheduleCard scope=scope/></Show>
        <h2>"Sent commands"</h2>
        <SentTable unit=unit/>
    }
}
