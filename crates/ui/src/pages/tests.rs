use firstbeep_core::ground::Note;
use firstbeep_core::language::Step;
use firstbeep_core::mission::Subsystem;
use firstbeep_core::run::{Procedure, ProcedureRun, QueueRun, procedures};
use firstbeep_core::{format, run};
use leptos::prelude::*;

use super::scripts::Scripts;
use crate::components::{PageHead, StartedBy, TimeLink, ViewOnlyNote, icon, report_link, step_mark, step_rows};
use crate::state::{Topic, use_ctx};

/// Test procedures, with a record of everything that was run.
#[component]
pub fn TestsPage() -> impl IntoView {
    let runs = use_ctx().runs;
    let selected = RwSignal::new(runs.procedure.with_untracked(|r| r.as_ref().map_or(0, |r| r.procedure)));
    let list = procedures().iter().enumerate().map(|(i, procedure)| {
        view! { <ProcedureButton index=i procedure=procedure selected=selected/> }
    });
    let details = move || {
        let index = selected.get();
        procedures().get(index).map(|procedure| view! { <ProcedureCard index=index procedure=procedure/> })
    };
    view! {
        <div class="page">
            <PageHead
                title="Tests"
                text="Scripted procedures that send commands, check telemetry and record the evidence."
            />
            <Scripts/>
            <Show when=|| !Procedure::proves_completion()>
                <p class="banner">
                    {icon("warn")}
                    "The packet standard in use does not report that a command completed. A pass rests on the values \
                    that are checked."
                </p>
            </Show>
            <Show when=|| !procedures().is_empty()><h2>"Procedures"</h2></Show>
            <div class="split tests"><div class="main-col">{list.collect_view()}</div>{details}</div>
            <QueueRecord/>
            <NoteRecord/>
            <ProcedureRecord/>
        </div>
    }
}

fn verdict_chip(passed: Option<bool>) -> AnyView {
    match passed {
        Some(true) => view! { <span class="chip ok">{icon("ok")}"Passed"</span> }.into_any(),
        Some(false) => view! { <span class="chip alarm">{icon("alarm")}"Failed"</span> }.into_any(),
        None => view! { <span class="chip">"Not run"</span> }.into_any(),
    }
}

#[component]
fn ProcedureButton(index: usize, procedure: &'static Procedure, selected: RwSignal<usize>) -> impl IntoView {
    let past = use_ctx().runs.past_procedures;
    let last = move || past.with(|p| p.iter().find(|r| r.procedure == index).and_then(|r| r.queue.finished));
    let steps = procedure.steps().map_or(0, |steps| steps.len());
    view! {
        <button
            type="button"
            class="card proc"
            class:on=move || selected.get() == index
            on:click=move |_| selected.set(index)
        >
            <span class="row"><b>{procedure.name}</b>{move || verdict_chip(last())}</span>
            <small class="mono">{format!("{} · {} · {steps} steps", procedure.id, procedure.subsystem.key)}</small>
        </button>
    }
}

#[component]
fn ProcedureCard(index: usize, procedure: &'static Procedure) -> impl IntoView {
    let ctx = use_ctx();
    let runs = ctx.runs;
    // The current run, if it is of this procedure.
    let run = Memo::new(move |_| runs.procedure.get().filter(|r| r.procedure == index).map(|r| r.queue));
    let finished = move || run.with(|r| r.as_ref().and_then(|r| r.finished));
    let is_busy = Memo::new(move |_| runs.is_busy());
    let label = move || {
        if runs.is_procedure_running() {
            "Running"
        } else if is_busy.get() {
            "Bench is busy"
        } else if run.with(Option::is_some) {
            "Run again"
        } else {
            "Run test"
        }
    };
    let steps = match procedure.steps() {
        Ok(steps) => steps
            .into_iter()
            .enumerate()
            .map(|(i, step)| view! { <StepRow index=i step=step run=run/> })
            .collect_view()
            .into_any(),
        Err(mistake) => view! { <li class="alarm-text">{mistake}</li> }.into_any(),
    };
    view! {
        <section
            class="card form run"
            class:pass=move || finished() == Some(true)
            class:fail=move || finished() == Some(false)
        >
            <header>
                <div>
                    <h2>{procedure.name}</h2>
                    <p class="mono muted">{format!("{} · verifies {}", procedure.id, procedure.requirement)}</p>
                    <Show when=move || run.with(|r| r.as_ref().is_some_and(|r| !r.is_over()))><StartedBy/></Show>
                </div>
                <button
                    type="button"
                    class="send"
                    disabled=move || is_busy.get() || ctx.view_only().is_some()
                    on:click=move |_| runs.start_procedure(index)
                >
                    {move || icon(if ctx.view_only().is_some() { "lock" } else { "play" })}<span>{label}</span>
                </button>
            </header>
            <ViewOnlyNote/>
            <ol class="steps">{steps}</ol>
            {move || run.get().and_then(|r| verdict(&r)).map(|text| view! { <p class="verdict">{text}</p> })}
        </section>
    }
}

fn verdict(run: &QueueRun) -> Option<String> {
    let took = run.step_started - run.started;
    let steps = run.results.len();
    run.finished.map(|passed| {
        if passed {
            format!("Passed in {took:.1} s. All {steps} steps met their criteria.")
        } else {
            format!("Failed at step {steps} after {took:.1} s.")
        }
    })
}

#[component]
fn StepRow(index: usize, step: Step, run: Memo<Option<QueueRun>>) -> impl IntoView {
    let result = Memo::new(move |_| run.with(|r| r.as_ref().and_then(|r| r.results.get(index).cloned())));
    let is_active =
        Memo::new(move |_| run.with(|r| r.as_ref().is_some_and(|r| !r.is_over() && r.results.len() == index)));
    let note = move || match result.get() {
        Some(result) => result.note,
        None if is_active.get() => "Checking".into(),
        None => String::new(),
    };
    view! {
        <li>
            {move || step_mark(index + 1, result.get().map(|r| r.ok), is_active.get())}
            <div class="grow"><b>{step.text()}</b><small>{note}</small></div>
            <time class="num muted">{move || result.get().map(|r| format::clock_ms(r.t))}</time>
        </li>
    }
}

/// Finished procedures.
#[component]
fn ProcedureRecord() -> impl IntoView {
    let past = use_ctx().runs.past_procedures;
    let row = |past: ProcedureRun| {
        let definition = past.definition()?;
        let passed = past.queue.results.iter().filter(|r| r.ok).count();
        Some(view! {
            <tr>
                <td class="num muted">{format::clock(past.queue.started)}</td>
                <td>{definition.name}</td>
                <td class="mono">{definition.requirement}</td>
                <td class="r num">{format!("{passed}/{}", past.queue.steps.len())}</td>
                <td>{verdict_chip(past.queue.finished)}</td>
                <td class="r">{report_link(past.queue.started)}</td>
            </tr>
        })
    };
    view! {
        <Show when=move || past.with(|p| !p.is_empty())>
            <h2>"Runs this session"</h2>
            <div class="card flush">
                <table class="grid">
                    <thead>
                        <tr>
                            <th>"Started"</th>
                            <th>"Procedure"</th>
                            <th>"Requirement"</th>
                            <th class="r">"Steps"</th>
                            <th>"Result"</th>
                            <th></th>
                        </tr>
                    </thead>
                    <tbody>{move || past.get().into_iter().map(row).collect_view()}</tbody>
                </table>
            </div>
        </Show>
    }
}

/// Finished queues from the command box.
#[component]
fn QueueRecord() -> impl IntoView {
    let past = use_ctx().runs.past_queues;
    let row = |past: run::QueueRun| {
        let (class, symbol) = if past.finished == Some(true) { ("chip ok", "ok") } else { ("chip alarm", "alarm") };
        view! {
            <details class="quick">
                <summary>
                    <time class="num muted">{format::clock(past.started)}</time>
                    <span class="mono grow wrap">{past.text.clone()}</span>
                    <span class=class>{icon(symbol)}{past.verdict()}</span>
                </summary>
                <ol>{step_rows(&past)}</ol>
            </details>
        }
    };
    view! {
        <Show when=move || past.with(|p| !p.is_empty())>
            <h2>"Quick tests and queues"</h2>
            <div class="card flush">{move || past.get().into_iter().map(row).collect_view()}</div>
        </Show>
    }
}

#[component]
fn NoteRecord() -> impl IntoView {
    let notes = use_ctx().memo(Topic::Activity, |ground| ground.notes.iter().rev().cloned().collect::<Vec<_>>());
    let row = |note: Note| {
        // Opens the subsystem it is about, or the first one for the whole bench.
        let link = note
            .subsystem
            .or(Subsystem::all().next())
            .map(|subsystem| view! { <TimeLink t=note.t param=subsystem.hero/> });
        view! {
            <li class="alert-row">
                {link}<span class="grow wrap">{note.text}</span>
                <small class="faint">{note.by}</small>
                <small class="mono faint">{note.subsystem.map_or("Bench", |subsystem| subsystem.key)}</small>
            </li>
        }
    };
    view! {
        <Show when=move || notes.with(|n| !n.is_empty())>
            <h2>"Notes"</h2>
            <div class="card flush"><ul>{move || notes.get().into_iter().map(row).collect_view()}</ul></div>
        </Show>
    }
}
