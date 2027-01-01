//! Earlier recordings, and what can be done with each.

use firstbeep_core::format;
use firstbeep_core::traffic::size_text;
use leptos::prelude::*;
use web_sys::HtmlInputElement;

use super::menu::{Menu, RowMenu, Shows};
use super::shelf::{Recording, ShelfState};
use crate::components::{SearchField, icon, matches};
use crate::link::{open_recording, request};

/// From so many recordings on, there is a search.
const MANY: usize = 8;

#[component]
pub fn Earlier(state: ShelfState, menu: Menu) -> impl IntoView {
    let all = state.part(|shelf| shelf.earlier.clone());
    let can_change = state.part(|shelf| shelf.can_change);
    let search = RwSignal::new(String::new());
    let shown = move || {
        let fits = |r: &Recording| matches(&search.get(), &format!("{} {} {}", r.title, r.begin(), r.mission));
        all.get().unwrap_or_default().into_iter().filter(fits).collect::<Vec<_>>()
    };
    let count = move || all.with(|all| all.as_ref().map_or(0, Vec::len));
    let nothing = move || if count() == 0 { "No earlier recordings in this folder." } else { "Nothing matches." };
    let has_many = move || count() > MANY;
    let summary = move || {
        let bytes: u64 = all.with(|all| all.iter().flatten().map(|recording| recording.bytes).sum());
        match count() {
            0 => String::new(),
            count => format!("{count}, {}", size_text(bytes as f64)),
        }
    };
    let importing = RwSignal::new(None::<String>);
    let problem = RwSignal::new(None::<String>);
    view! {
        <section class="earlier">
            <header class="row">
                <h2>"Earlier recordings "<small class="muted num">{summary}</small></h2>
                <Show when=move || can_change.get() == Some(true)>
                    <label class="btn file" class:busy=move || importing.with(Option::is_some)>
                        {icon("upload")}
                        {move || importing.get().unwrap_or_else(|| "Import".into())}
                        <input
                            type="file"
                            accept=".db"
                            disabled=move || importing.with(Option::is_some)
                            on:change=move |e| import(state, event_target(&e), importing, problem)
                        />
                    </label>
                </Show>
            </header>
            {move || problem.get().map(|why| view! { <p class="banner" role="alert">{icon("warn")}{why}</p> })}
            <Show when=has_many><SearchField text=search label="Search by name, date or mission"/></Show>
            <div class="card flush">
                <ul class="recordings">
                    <For
                        each=shown
                        key=identity
                        children=move |recording| view! { <Row recording=recording menu=menu/> }
                    />
                </ul>
                <Show when=move || shown().is_empty()>
                    <p class="empty">
                        {nothing}
                    </p>
                </Show>
            </div>
        </section>
    }
}

/// A row is made again when anything in it changes.
fn identity(recording: &Recording) -> (String, String, u64, u64) {
    (recording.name.clone(), recording.title.clone(), recording.records, recording.bytes)
}

fn import(
    state: ShelfState,
    input: HtmlInputElement,
    importing: RwSignal<Option<String>>,
    problem: RwSignal<Option<String>>,
) {
    let Some(file) = input.files().and_then(|files| files.get(0)) else { return };
    importing.set(Some(format!("Importing {}", size_text(file.size()))));
    problem.set(None);
    leptos::task::spawn_local(async move {
        let result = request("POST", "/recordings/import", Some(file.into())).await;
        // Only now, because this lets go of the file.
        input.set_value("");
        importing.try_set(None);
        problem.try_set(result.err());
        state.ask();
    });
}

#[component]
fn Row(recording: Recording, menu: Menu) -> impl IntoView {
    let facts = [
        (!recording.title.is_empty()).then(|| recording.begin()),
        Some(format::span(recording.length())),
        Some(format!("{} records", recording.records)),
        Some(size_text(recording.bytes as f64)),
        Some(recording.mission.clone()).filter(|name| !name.is_empty()),
    ];
    let facts: Vec<String> = facts.into_iter().flatten().collect();
    let lost = (recording.lost > 0).then(|| {
        view! { <span class="chip warn" title="Known to be missing">{format!("{} lost", recording.lost)}</span> }
    });
    let cut_off = recording.is_open.then(|| {
        let why = "The recorder ended without closing it. What it had stored is here";
        view! { <span class="chip" title=why>"Cut off"</span> }
    });
    let imported = recording.is_imported().then(|| view! { <span class="chip">"Imported"</span> });
    let name = recording.name.clone();
    let open = if recording.parts().count() > 1 {
        let recording = recording.clone();
        let choose = move |e| menu.open(&e, &recording, Shows::Parts);
        view! {
            <button type="button" class="btn" popovertarget="recording-menu" on:click=choose>
                "Open"{icon("down")}
            </button>
        }
        .into_any()
    } else {
        let open = move |_| open_recording(&name, 0);
        view! { <button type="button" class="btn" on:click=open disabled=recording.records == 0>"Open"</button> }
            .into_any()
    };
    view! {
        <li>
            <div class="grow">
                <b class="num">{recording.label()}</b>
                {imported}
                {cut_off}
                {lost}
                <small class="muted num">{facts.join(" · ")}</small>
            </div>
            <div class="actions">{open}<RowMenu recording=recording menu=menu/></div>
        </li>
    }
}
