use firstbeep_core::ground::Outcome;
use firstbeep_core::mission::{Scope, Subsystem};
use leptos::prelude::*;

use crate::components::{Choice, ScopePills, TimeLink, destination, outcome_class, scope_of, stage_dots};
use crate::state::{Topic, use_ctx};

const SHOWN: usize = 50;

const RESULTS: [(Option<Outcome>, &str); 5] = [
    (None, "Any result"),
    (Some(Outcome::Done), "Completed"),
    (Some(Outcome::Failed), "Rejected"),
    (Some(Outcome::TimedOut), "No answer"),
    (Some(Outcome::Unconfirmed), "Not confirmed"),
];

/// The commands sent in this session, newest first.
#[component]
pub fn SentTable(subsystem: Signal<Option<Subsystem>>) -> impl IntoView {
    let ctx = use_ctx();
    let chosen = RwSignal::new(Scope::default());
    let result = RwSignal::new(None::<Outcome>);
    let scope = scope_of(subsystem, chosen);
    let ids = ctx.memo(Topic::Activity, move |ground| {
        let (scope, result) = (scope.get(), result.get());
        let ours = ground.commands.iter().rev().filter(|c| scope.includes(c.app));
        ours.filter(|c| result.is_none_or(|r| r == c.outcome)).take(SHOWN).map(|c| c.id).collect::<Vec<_>>()
    });
    let choice = move |(outcome, label): (Option<Outcome>, &'static str)| {
        let is_on = Signal::derive(move || result.get() == outcome);
        view! { <Choice is_on=is_on on_choose=move || result.set(outcome)>{label}</Choice> }
    };
    let nothing = move || {
        let is_filtered = scope.get() != Scope::default() || result.get().is_some();
        if is_filtered { "No commands match these filters." } else { "No commands sent yet." }
    };
    let dropped = ctx.memo(Topic::Activity, |ground| ground.commands.dropped());
    view! {
        <div class="filters">
            <ScopePills chosen=chosen subsystem=subsystem/>
            <div class="pills" role="group" aria-label="Result">{RESULTS.map(choice).into_iter().collect_view()}</div>
        </div>
        <div class="card flush">
            <table class="grid">
                <thead>
                    <tr>
                        <th>"Sent"</th>
                        <th>"Command"</th>
                        <th>"Verification"</th>
                        <th class="hide-s">"Result"</th>
                        <th></th>
                    </tr>
                </thead>
                <tbody>
                    <For each=move || ids.get() key=|id| *id children=|id| view! { <Row id=id/> }/>
                </tbody>
            </table>
            <Show when=move || ids.with(Vec::is_empty)><p class="empty">{nothing}</p></Show>
            <Show when=move || dropped.get() != 0>
                <p class="empty">{move || format!("{} older commands are no longer kept.", dropped.get())}</p>
            </Show>
        </div>
    }
}

#[component]
fn Row(id: u32) -> impl IntoView {
    let ctx = use_ctx();
    let sent = ctx.memo(Topic::Activity, move |ground| ground.commands.get(id).cloned());
    move || {
        sent.get().map(|sent| {
            let text = sent.text.clone();
            view! {
                <tr>
                    <td class="num muted">
                        <TimeLink t=sent.t param=sent.shows()/>
                        <small class="mono">{format!("TC {}", sent.count)}</small>
                    </td>
                    <td class="mono wrap">{sent.text.clone()}<small class="to">{destination(&sent)}</small></td>
                    <td>{stage_dots(&sent)}</td>
                    <td class=format!("hide-s {}-text", outcome_class(sent.outcome))>{sent.summary()}</td>
                    <td class="r">
                        <button type="button" class="link" on:click=move |_| ctx.desk.compose(text.clone())>
                            "Reuse"
                        </button>
                    </td>
                </tr>
            }
        })
    }
}
