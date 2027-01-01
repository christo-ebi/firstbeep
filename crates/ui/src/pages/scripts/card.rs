//! One test: what it will do, what it did, and the script itself.

use firstbeep_core::format;
use firstbeep_core::run::{TestRun, TestStep, Verdict};
use leptos::prelude::*;

use super::catalog::{Planned, Test};
use super::is_of;
use crate::components::{Choice, SendButton, ViewOnlyNote, icon, report_link};
use crate::link::{Mode, answer_test, run_test, stop_test};
use crate::state::{Topic, use_ctx};

#[derive(Clone, Copy, PartialEq)]
enum View {
    Steps,
    LastRun,
    Script,
}

#[component]
pub fn TestCard(test: Test) -> impl IntoView {
    let ctx = use_ctx();
    let key = test.key();
    let run = ctx.memo(Topic::Activity, move |ground| ground.tests.iter().rev().find(|run| is_of(run, &key)).cloned());
    let is_running = Memo::new(move |_| run.with(|r| r.as_ref().is_some_and(|r| r.end.is_none())));
    let has_run = Memo::new(move |_| run.with(Option::is_some));
    let verdict = move || run.with(|r| r.as_ref().and_then(|r| r.end.as_ref().map(|(verdict, ..)| *verdict)));
    // Before a run, what it will do. Then, what comes of it.
    let view = RwSignal::new(if has_run.get_untracked() { View::LastRun } else { View::Steps });
    Effect::new(move |before: Option<bool>| {
        let now = is_running.get();
        if now && before == Some(false) {
            view.set(View::LastRun);
        }
        now
    });
    let can_run = Memo::new(move |_| ctx.link.with(|view| view.mode == Mode::Live && view.can_command));
    let (file, name) = (test.file.clone(), test.name.clone());
    let start = Callback::new(move |()| run_test(&file, &name));
    let is_critical = test.is_critical;
    let button = move || {
        if is_running.get() {
            view! {
                <button type="button" class="btn" disabled=move || !can_run.get() on:click=|_| stop_test()>
                    {icon("stop")}"Stop"
                </button>
            }
            .into_any()
        } else {
            let disabled = Signal::derive(move || !can_run.get());
            view! { <SendButton is_critical disabled on_send=start label="Run test" symbol="play"/> }.into_any()
        }
    };
    let choice = move |(wanted, label): (View, &'static str)| {
        let is_on = Signal::derive(move || view.get() == wanted);
        view! { <Choice is_on=is_on on_choose=move || view.set(wanted)>{label}</Choice> }
    };
    let question = move || run.with(|r| r.as_ref().and_then(|r| r.question.clone()));
    let shown = StoredValue::new_local(test.clone());
    let content = move || {
        shown.with_value(|test| match view.get() {
            View::Steps => plan(test).into_any(),
            View::LastRun => run.with(|run| run.as_ref().map(result)).into_any(),
            View::Script => script(test).into_any(),
        })
    };
    view! {
        <section
            class="card form run"
            class:pass=move || verdict() == Some(Verdict::Passed)
            class:fail=move || verdict() == Some(Verdict::Failed)
        >
            <header>
                <div>
                    <h2>{test.title()}</h2>
                    <p class="mono muted">{format!("{} · {}", test.file, test.name)}</p>
                </div>
                {button}
            </header>
            <ViewOnlyNote/>
            <Show when=move || is_critical && !is_running.get()>
                <p class="hint">"This script sends critical commands. Press and hold to run it."</p>
            </Show>
            <div class="seg" role="group" aria-label="What to show">
                {choice((View::Steps, "Steps"))}
                <Show when=move || has_run.get()>{choice((View::LastRun, "Last run"))}</Show>
                {choice((View::Script, "Script"))}
            </div>
            <div class="shown">{content}</div>
            {move || question().map(|text| view! { <Question text can_answer=can_run/> })}
        </section>
    }
}

/// What the test will do.
fn plan(test: &Test) -> impl IntoView + use<> {
    let after = (!test.after.is_empty()).then(|| {
        view! {
            <h3>"Afterwards, however it ends"</h3>
            <ol class="plan-steps">{planned_rows(&test.after)}</ol>
        }
    });
    view! { <ol class="plan-steps">{planned_rows(&test.steps)}</ol> {after} }
}

/// The steps, where those within a function of the script can be opened.
fn planned_rows(steps: &[Planned]) -> Vec<AnyView> {
    let mut rows = vec![];
    let mut rest = steps;
    while let Some((step, later)) = rest.split_first() {
        let is_within = |other: &&Planned| other.depth > step.depth;
        let count = if step.kind == "do" { later.iter().take_while(is_within).count() } else { 0 };
        let (within, later) = later.split_at_checked(count).unwrap_or_default();
        rows.push(if within.is_empty() {
            view! { <li>{planned_row(step)}</li> }.into_any()
        } else {
            view! {
                <li>
                    <details>
                        <summary>{planned_row(step)}</summary>
                        <ol>{planned_rows(within)}</ol>
                    </details>
                </li>
            }
            .into_any()
        });
        rest = later;
    }
    rows
}

fn planned_row(step: &Planned) -> impl IntoView + use<> {
    let symbol = match step.kind.as_str() {
        "send" => "up",
        "expect" => "ok",
        "event" => "events",
        "tm" | "let" => "telemetry",
        "wait" => "clock",
        "fail" => "close",
        "do" => "chevron",
        "if" | "for" => "queue",
        _ => "note",
    };
    let line = (step.line > 0).then(|| view! { <small class="mono faint">{step.line}</small> });
    let note = (!step.note.is_empty()).then(|| view! { <small>{step.note.clone()}</small> });
    view! {
        <div class=format!("step is-{}", step.kind) style=format!("--depth:{}", step.depth.min(6))>
            {icon(symbol)}<div class="grow"><span>{step.text.clone()}</span>{note}</div>{line}
        </div>
    }
}

fn script(test: &Test) -> impl IntoView + use<> {
    let line = |(number, text): &(usize, String)| view! { <li value=*number>{text.clone()}</li> };
    view! { <ol class="script mono">{test.lines.iter().map(line).collect_view()}</ol> }
}

fn result(run: &TestRun) -> impl IntoView + use<> {
    let end = run.end.as_ref().map(|(verdict, t, note)| {
        let took = format::span(t - run.started);
        let text = if note.is_empty() {
            format!("{} in {took}", verdict.label())
        } else {
            format!("{} after {took}. {note}", verdict.label())
        };
        view! { <p class="row"><span class="verdict">{text}</span>{report_link(run.started)}</p> }
    });
    let by = (!run.by.is_empty()).then(|| view! { <small class="muted">"Started by "{run.by.clone()}</small> });
    view! { {by} <ol class="steps">{run.steps.iter().map(step_row).collect_view()}</ol> {end} }
}

#[component]
fn Question(text: String, can_answer: Memo<bool>) -> impl IntoView {
    let answer = move |yes: bool, label: &'static str| {
        view! {
            <button type="button" class="btn" disabled=move || !can_answer.get() on:click=move |_| answer_test(yes)>
                {label}
            </button>
        }
    };
    view! {
        <div class="question" role="alert">
            <b class="grow">{text}</b>{answer(true, "Yes")}{answer(false, "No")}
        </div>
    }
}

fn step_row(step: &TestStep) -> impl IntoView + use<> {
    let (class, sign) = match step.mark {
        Some(true) => ("mark ok", icon("ok").into_any()),
        Some(false) => ("mark alarm", icon("close").into_any()),
        None => ("mark", "·".into_any()),
    };
    let line = (step.line > 0).then(|| view! { <small class="mono faint">{format!("line {}", step.line)}</small> });
    view! {
        <li>
            <i class=class>{sign}</i>
            <div class="grow"><b>{step.text.clone()}</b><small>{step.note.clone()}</small></div>
            <div class="r">
                <time class="num muted">{format::clock_ms(step.t)}</time>{line}
            </div>
        </li>
    }
}
