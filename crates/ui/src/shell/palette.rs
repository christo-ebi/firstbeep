use std::time::Duration;

use firstbeep_core::mission::messages::address;
use firstbeep_core::mission::{Command, Param, Subsystem};
use leptos::ev::KeyboardEvent;
use leptos::html::{Input, Li};
use leptos::prelude::*;
use leptos_router::NavigateOptions;
use leptos_router::hooks::use_navigate;

use super::PAGES;
use crate::components::{icon, param_href, subsystem_href};
use crate::folder::use_path;
use crate::state::use_ctx;

#[derive(Clone, PartialEq)]
enum Target {
    Page(String),
    /// Text for the command box.
    Compose(String),
}

#[derive(Clone, PartialEq)]
struct Hit {
    group: &'static str,
    symbol: &'static str,
    title: String,
    detail: String,
    target: Target,
}

/// Pages, subsystems, parameters and commands that match.
fn search(text: &str) -> Vec<Hit> {
    let text = text.trim().to_lowercase();
    let fits = |words: &str| text.is_empty() || words.to_lowercase().contains(&text);
    // Without a search, the list shows where one can go, not everything there is.
    let (subsystems, params, commands) = if text.is_empty() { (usize::MAX, 0, 3) } else { (3, 5, 5) };
    let pages = PAGES.iter().filter(|page| fits(page.title)).map(|page| Hit {
        group: "Pages",
        symbol: page.symbol,
        title: page.title.into(),
        detail: String::new(),
        target: Target::Page(page.address.into()),
    });
    let subsystems =
        Subsystem::all().filter(|subsystem| fits(&subsystem_words(*subsystem))).take(subsystems).map(|subsystem| Hit {
            group: "Subsystems",
            symbol: "bench",
            title: subsystem.name.into(),
            detail: subsystem.key.into(),
            target: Target::Page(subsystem_href(subsystem)),
        });
    let params = Param::all().filter(|param| fits(&param.search_text())).take(params).map(|param| Hit {
        group: "Parameters",
        symbol: "telemetry",
        title: param.name.into(),
        detail: param.path(),
        target: Target::Page(param_href(param)),
    });
    let commands = Command::offered().filter(|c| fits(&c.search_text())).take(commands).map(|command| Hit {
        group: "Commands",
        symbol: "commands",
        title: command.title.into(),
        detail: command.path(),
        target: Target::Compose(match command.args.first() {
            Some(arg) => format!("{} {}=", command.path(), arg.name),
            None => command.path(),
        }),
    });
    pages.chain(subsystems).chain(params).chain(commands).collect()
}

fn subsystem_words(subsystem: Subsystem) -> String {
    let apps = subsystem.apps().map(|app| format!("{} {} 0x{:x}", app.name, address(app), app.apid));
    std::iter::once(format!("{} {}", subsystem.name, subsystem.key)).chain(apps).collect::<Vec<_>>().join(" ")
}

/// Search over the whole app, opened with Ctrl K.
#[component]
pub fn Palette() -> impl IntoView {
    let ctx = use_ctx();
    let navigate = StoredValue::new_local(use_navigate());
    let path = use_path();
    let text = RwSignal::new(String::new());
    let marked = RwSignal::new(0usize);
    let input = NodeRef::<Input>::new();
    let hits = Memo::new(move |_| search(&text.get()));
    Effect::new(move |_| {
        if ctx.shows_palette.get() {
            text.set(String::new());
            marked.set(0);
            request_animation_frame(move || {
                if let Some(input) = input.get_untracked() {
                    let _ = input.focus();
                }
            });
        }
    });
    let go = Callback::new(move |target: Target| {
        let open = |address: &str| navigate.with_value(|go| go(address, NavigateOptions::default()));
        ctx.shows_palette.set(false);
        match target {
            Target::Page(address) => open(&address),
            Target::Compose(line) => {
                // The command box is on the bench and subsystem pages.
                let path = path.get_untracked();
                if path != "/" && !path.starts_with("/subsystem/") {
                    open("/");
                }
                set_timeout(move || ctx.desk.compose(line), Duration::from_millis(60));
            }
        }
    });
    let press = move |e: KeyboardEvent| {
        let count = hits.with_untracked(Vec::len);
        let step = |by: usize| marked.update(|m| *m = (*m + by).checked_rem(count).unwrap_or(0));
        match e.key().as_str() {
            "ArrowDown" => step(1),
            "ArrowUp" => step(count.saturating_sub(1)),
            "Enter" => {
                let hit = hits.with_untracked(|h| h.get(marked.get_untracked()).cloned());
                if let Some(hit) = hit {
                    go.run(hit.target);
                }
            }
            "Tab" => {}
            _ => return,
        }
        e.prevent_default();
    };
    let type_text = move |e| {
        text.set(event_target_value(&e));
        marked.set(0);
    };
    view! {
        <Show when=move || ctx.shows_palette.get()>
            <div class="scrim" on:click=move |_| ctx.shows_palette.set(false)></div>
            <div class="palette" role="dialog" aria-modal="true" aria-label="Search">
                <label>
                    {icon("search")}
                    <input
                        node_ref=input
                        type="text"
                        placeholder="Search parameters, commands and pages"
                        aria-label="Search"
                        prop:value=move || text.get()
                        on:input=type_text
                        on:keydown=press
                    />
                </label>
                <ul>{move || rows(hits.get(), marked, go)}</ul>
                <Show when=move || hits.with(Vec::is_empty)><p class="empty">"Nothing found."</p></Show>
            </div>
        </Show>
    }
}

fn rows(hits: Vec<Hit>, marked: RwSignal<usize>, go: Callback<Target>) -> impl IntoView {
    let mut group = "";
    let mut views = vec![];
    for (i, hit) in hits.into_iter().enumerate() {
        let heading =
            (hit.group != group).then(|| view! { <li class="nav-label" role="presentation">{hit.group}</li> });
        group = hit.group;
        views.push(view! { {heading}<HitRow hit=hit row=i marked=marked on_go=go/> });
    }
    views.into_iter().collect_view()
}

#[component]
fn HitRow(hit: Hit, row: usize, marked: RwSignal<usize>, on_go: Callback<Target>) -> impl IntoView {
    let element = NodeRef::<Li>::new();
    Effect::new(move |_| {
        // Keeps the marked row in view when moving with the keys.
        if marked.get() == row
            && row > 0
            && let Some(element) = element.get()
        {
            element.scroll_into_view_with_bool(false);
        }
    });
    let point = move |_| {
        if marked.get_untracked() != row {
            marked.set(row);
        }
    };
    let target = hit.target;
    view! {
        <li
            node_ref=element
            class="hit"
            class:on=move || marked.get() == row
            on:pointermove=point
            on:click=move |_| on_go.run(target.clone())
        >
            {icon(hit.symbol)}<span class="grow">{hit.title}</span><small class="mono">{hit.detail}</small>
        </li>
    }
}
