use firstbeep_core::format;
use firstbeep_core::ground::Outcome;
use firstbeep_core::mission::{Subsystem, mission};
use leptos::prelude::*;
use leptos_router::hooks::use_location;

use super::{ControlMenu, LinkMenu, PAGES};
use crate::components::icon;
use crate::folder::{in_folder, use_path};
use crate::state::{Topic, use_ctx};

#[component]
pub fn TopBar() -> impl IntoView {
    let ctx = use_ctx();
    let path = use_path();
    let place = move || {
        let path = path.get();
        if let Some(key) = path.strip_prefix("/subsystem/") {
            return Subsystem::by_key(key).map(|subsystem| subsystem.key);
        }
        PAGES.iter().skip(1).find(|page| page.address == path).map(|page| page.title)
    };
    let crumb = move || place().map(|name| view! { {icon("chevron")}<span>{name}</span> });
    view! {
        <header class="top">
            <div class="lead">
                <HistoryButtons/>
                <div class="crumbs" class:deep=move || place().is_some()>
                    <a href=in_folder("/") title=mission().about>{mission().name}</a>{crumb}
                </div>
            </div>
            <button type="button" class="search-btn" on:click=move |_| ctx.shows_palette.set(true)>
                {icon("search")}<span>"Search the bench"</span><kbd>"Ctrl K"</kbd>
            </button>
            <div class="top-right">
                <RunningChips/>
                <ControlMenu/>
                <LinkMenu/>
                <time class="num">{move || format::clock(ctx.now.get())}" UTC"</time>
            </div>
        </header>
    }
}

#[component]
fn HistoryButtons() -> impl IntoView {
    let location = use_location();
    // How far back and forward the history goes, where the browser says so.
    let can_go = RwSignal::new((true, true));
    Effect::new(move |_| {
        location.pathname.track();
        location.search.track();
        request_animation_frame(move || {
            let navigation = js_sys::Reflect::get(&window(), &"navigation".into()).unwrap_or_default();
            let can = |name: &str| {
                let value = js_sys::Reflect::get(&navigation, &name.into()).ok();
                value.and_then(|v| v.as_bool()).unwrap_or(true)
            };
            can_go.try_set((can("canGoBack"), can("canGoForward")));
        });
    });
    let step = |by: i32| {
        if let Ok(history) = window().history() {
            let _ = history.go_with_delta(by);
        }
    };
    view! {
        <div class="history">
            <button
                type="button"
                class="icon-btn"
                aria-label="Back"
                title="Back"
                disabled=move || !can_go.get().0
                on:click=move |_| step(-1)
            >
                {icon("back")}
            </button>
            <button
                type="button"
                class="icon-btn"
                aria-label="Forward"
                title="Forward"
                disabled=move || !can_go.get().1
                on:click=move |_| step(1)
            >
                {icon("forward")}
            </button>
        </div>
    }
}

/// What is going on right now, with a way to stop it from any page.
#[component]
fn RunningChips() -> impl IntoView {
    let ctx = use_ctx();
    let scheduled = ctx.memo(Topic::Activity, |ground| ground.schedule.waiting().count());
    let running =
        ctx.memo(Topic::Activity, |ground| ground.commands.iter().filter(|c| c.outcome == Outcome::Running).count());
    let queue = move || {
        ctx.runs.queue.get().filter(|run| !run.is_over()).map(|run| {
            view! {
                <span class="chip run queue-chip" title=run.text.clone()>
                    "Queue: "{run.verdict().to_lowercase()}
                    <button type="button" disabled=move || ctx.view_only().is_some() on:click=move |_| ctx.runs.stop()>"Stop"</button>
                </span>
            }
        })
    };
    let sheet = move || {
        ctx.runs.sheet.get().filter(|run| !run.is_over()).map(|run| {
            let class = if run.is_waiting() { "chip warn queue-chip" } else { "chip run queue-chip" };
            let (key, name, status) = (run.sheet.clone(), run.name.clone(), run.status());
            let stop = move |_| ctx.runs.stop();
            view! {
                <span class=class>
                    <a
                        href=in_folder("/runsheets")
                        title=name
                        on:click=move |_| ctx.sheets.select_key(&key)
                    >
                        {status}
                    </a>
                    <button type="button" disabled=move || ctx.view_only().is_some() on:click=stop>"Stop"</button>
                </span>
            }
        })
    };
    view! {
        {queue}{sheet}
        <Show when=move || scheduled.get() != 0>
            <a
                href=in_folder("/commands")
                class="chip sched"
                title="Time-tagged commands waiting on board"
            >
                {icon("clock")}{move || scheduled.get()}" scheduled"
            </a>
        </Show>
        <Show when=move || running.get() != 0>
            <span class="chip run">{move || running.get()}" in progress"</span>
        </Show>
    }
}
