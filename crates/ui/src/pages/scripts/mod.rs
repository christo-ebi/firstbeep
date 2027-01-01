//! Test scripts of the mission, which the server runs, and what they found.

mod card;
mod catalog;

use firstbeep_core::format;
use firstbeep_core::run::{TestRun, Verdict};
use leptos::prelude::*;

use crate::browser;
use crate::components::{icon, report_link};
use crate::link::fetch_text;
use crate::state::{Topic, use_ctx};
use card::TestCard;
use catalog::{Catalog, Key, Script, Test};

fn is_of(run: &TestRun, key: &Key) -> bool {
    run.file == key.0 && run.name == key.1
}

#[component]
pub fn Scripts() -> impl IntoView {
    let ctx = use_ctx();
    // None until the list has arrived.
    let catalog = RwSignal::new_local(None::<Catalog>);
    let chosen = RwSignal::new(None::<Key>);
    leptos::task::spawn_local(async move {
        let text = fetch_text("/tests.txt").await.unwrap_or_default();
        catalog.try_set(Some(Catalog::read(&text)));
    });
    // Whoever started it, a running test is what everyone wants to see.
    let running = ctx.memo(Topic::Activity, |ground| ground.tests.running().map(|r| (r.file.clone(), r.name.clone())));
    // When it ends, it stays until another one is chosen.
    Effect::new(move |_| {
        if let Some(key) = running.get() {
            chosen.set(Some(key));
        }
    });
    let selected =
        Memo::new(move |_| chosen.get().or_else(|| catalog.with(|c| c.as_ref()?.tests().next().map(Test::key))));
    let scripts = move || catalog.get().unwrap_or_default().scripts;
    let broken = move || catalog.get().unwrap_or_default().broken;
    let problem = |(file, why): (String, String)| {
        view! {
            <p class="banner">{icon("warn")}<span><b class="mono">{file}</b>" cannot be used. "{why}</span></p>
        }
    };
    view! {
        {move || broken().into_iter().map(problem).collect_view()}
        <Show when=move || catalog.with(|c| c.as_ref().is_some_and(|c| c.scripts.is_empty()))>
            <p class="card empty">
                "This mission has no test scripts. Put them next to the mission file, in the folder “tests”."
            </p>
        </Show>
        <div class="split tests">
            <div class="main-col">
                {move || scripts().into_iter().map(|script| view! { <Group script selected chosen/> }).collect_view()}
            </div>
            {move || {
                let key = selected.get()?;
                let test = catalog.with(|c| c.as_ref()?.tests().find(|test| test.key() == key).cloned())?;
                Some(view! { <TestCard test=test/> })
            }}
        </div>
        <Record/>
    }
}

fn verdict_chip(verdict: Option<Verdict>) -> impl IntoView {
    let (class, symbol, text) = match verdict {
        Some(Verdict::Passed) => ("chip ok", Some("ok"), "Passed"),
        Some(Verdict::Failed) => ("chip alarm", Some("alarm"), "Failed"),
        Some(other) => ("chip", Some("warn"), other.label()),
        None => ("chip", None, "Not run"),
    };
    view! { <span class=class>{symbol.map(icon)}{text}</span> }
}

/// The tests of a script, under what the script is about.
#[component]
fn Group(script: Script, selected: Memo<Option<Key>>, chosen: RwSignal<Option<Key>>) -> impl IntoView {
    let keys: Vec<Key> = script.tests.iter().map(Test::key).collect();
    let count = keys.len();
    let passed = use_ctx().memo(Topic::Activity, move |ground| {
        let last = |key: &Key| ground.tests.iter().rev().find(|run| is_of(run, key));
        let has_passed = |run: &TestRun| matches!(run.end, Some((Verdict::Passed, ..)));
        keys.iter().filter(|key| last(key).is_some_and(has_passed)).count()
    });
    let about = if script.about.is_empty() { script.file.clone() } else { script.about.clone() };
    let tests = script.tests.into_iter().map(|test| view! { <TestButton test selected chosen/> }).collect_view();
    view! {
        <section class="test-group">
            <header class="row">
                <h3>{about}</h3>
                <small class="muted num">{move || format!("{} of {count} passed", passed.get())}</small>
            </header>
            <div class="card flush">{tests}</div>
        </section>
    }
}

#[component]
fn TestButton(test: Test, selected: Memo<Option<Key>>, chosen: RwSignal<Option<Key>>) -> impl IntoView {
    let ctx = use_ctx();
    let key = test.key();
    let (ours, wanted) = (key.clone(), key.clone());
    let last = ctx.memo(Topic::Activity, move |ground| {
        let run = ground.tests.iter().rev().find(|run| is_of(run, &ours))?;
        Some(run.end.as_ref().map(|(verdict, ..)| *verdict))
    });
    let state = move || match last.get() {
        Some(None) => view! { <span class="chip accent">"Running"</span> }.into_any(),
        Some(verdict) => verdict_chip(verdict).into_any(),
        None => verdict_chip(None).into_any(),
    };
    let choose = move |_| {
        chosen.set(Some(key.clone()));
        // There the test is above the list, out of sight.
        if ctx.settings.is_narrow.get_untracked() {
            request_animation_frame(|| {
                if let Some(card) = browser::find(".split.tests > .run") {
                    card.scroll_into_view();
                }
            });
        }
    };
    view! {
        <button
            type="button"
            class="proc"
            class:on=move || selected.with(|s| s.as_ref() == Some(&wanted))
            on:click=choose
        >
            <span class="grow"><b>{test.title()}</b><small class="mono">{test.name.clone()}</small></span>
            {state}
        </button>
    }
}

/// Every test of this session, newest first.
#[component]
fn Record() -> impl IntoView {
    let runs = use_ctx().memo(Topic::Activity, |ground| {
        let row = |run: &TestRun| {
            let end = run.end.as_ref();
            (run.started, run.file.clone(), run.name.clone(), end.map(|(verdict, t, _)| (*verdict, t - run.started)))
        };
        ground.tests.iter().rev().map(row).collect::<Vec<_>>()
    });
    let row = |(started, file, name, end): (f64, String, String, Option<(Verdict, f64)>)| {
        view! {
            <tr>
                <td class="num muted">{format::clock(started)}</td>
                <td class="mono">{file}</td>
                <td class="mono">{name}</td>
                <td class="r num">{end.map(|(_, took)| format::span(took))}</td>
                <td>{end.map(|(verdict, _)| verdict_chip(Some(verdict)))}</td>
                <td class="r">{end.map(|_| report_link(started))}</td>
            </tr>
        }
    };
    view! {
        <Show when=move || runs.with(|r| !r.is_empty())>
            <h2>"Test scripts run in this session"</h2>
            <div class="card flush">
                <table class="grid">
                    <thead>
                        <tr>
                            <th>"Started"</th>
                            <th>"Script"</th>
                            <th>"Test"</th>
                            <th class="r">"Took"</th>
                            <th>"Result"</th>
                            <th></th>
                        </tr>
                    </thead>
                    <tbody>{move || runs.get().into_iter().map(row).collect_view()}</tbody>
                </table>
            </div>
        </Show>
    }
}
