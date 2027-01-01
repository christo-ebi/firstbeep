//! The "?" that explains how a subsystem reports on commands.

use firstbeep_core::mission::messages::{profile, stage_label, stage_report_name};
use firstbeep_core::mission::packets;
use firstbeep_core::proto::Stage;
use leptos::prelude::*;

use super::Help;

#[component]
pub fn ReportsHelp(id: &'static str) -> impl IntoView {
    let meaning = |stage: Stage| match stage {
        Stage::Accepted => "The packet arrived intact and is allowed.",
        Stage::Started => "The subsystem began to carry it out.",
        Stage::Progress => "It is part of the way through.",
        Stage::Completed => "It finished successfully.",
    };
    let can = packets().capabilities();
    let row = move |stage: &Stage| {
        view! {
            <div>
                <dt class="mono">{stage_report_name(*stage, true)}</dt>
                <dd><b>{stage_label(*stage)}". "</b>{meaning(*stage)}</dd>
            </div>
        }
    };
    let fact = |(name, text): &(&'static str, &'static str)| view! { <p><b>{*name}</b>{*text}</p> };
    let rows = if can.choose_reports {
        view! {
            <p>"After a command is sent, the subsystem reports back what became of it."</p>
            <dl class="help-list">{can.stages.iter().map(row).collect_view()}</dl>
            <p>
                "Each success report is only sent if the command asks for it. Failures of acceptance, start and \
                 completion are always reported."
            </p>
        }
        .into_any()
    } else {
        profile().command_help().iter().map(fact).collect_view().into_any()
    };
    view! { <Help id=id title="How a subsystem reports on commands">{rows}</Help> }
}
