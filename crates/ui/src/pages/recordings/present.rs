//! The recording that is being made, and where it goes.

use firstbeep_core::format;
use firstbeep_core::traffic::size_text;
use leptos::prelude::*;

use super::ask::Wish;
use super::menu::{Menu, RowMenu};
use super::shelf::{Recorder, ShelfState};
use crate::components::icon;

#[component]
pub fn Present(state: ShelfState, wish: RwSignal<Option<Wish>>, menu: Menu) -> impl IntoView {
    let recorder = state.part(|shelf| shelf.recorder);
    let recording = state.part(|shelf| shelf.present.clone());
    let can_change = state.part(|shelf| shelf.can_change);
    let is = move |wanted: Recorder| recorder.get() == Some(wanted);
    let status = move || match recorder.get().unwrap_or_default() {
        Recorder::Recording => ("pip live", "Recording"),
        Recorder::Stopped => ("pip warn", "Stopped"),
        Recorder::Failing => ("pip alarm", "Not recording: the disk may be full or broken"),
        Recorder::Gone => ("pip alarm", "The recorder is not running"),
    };
    let title = move || recording.get().flatten().map(|recording| recording.title).unwrap_or_default();
    let numbers = move || {
        let recording = recording.get().flatten().unwrap_or_default();
        [
            ("Began", if recording.from > 0.0 { recording.begin() } else { "Not yet".into() }, ""),
            ("Length", format::span(recording.length()), ""),
            ("Records", recording.records.to_string(), ""),
            ("Size", size_text(recording.bytes as f64), ""),
            ("Lost in the recorder", recording.lost.to_string(), if recording.lost > 0 { "warn-text" } else { "" }),
        ]
        .map(|(name, value, class)| view! { <div><dt>{name}</dt><dd class=format!("num {class}")>{value}</dd></div> })
        .into_iter()
        .collect_view()
    };
    let more = move || recording.get().flatten().map(|recording| view! { <RowMenu recording=recording menu=menu/> });
    view! {
        <section class="card flush present" aria-label="Present recording">
            <header>
                <i class=move || status().0></i>
                <div class="grow">
                    <h2>{move || status().1}</h2>
                    <Show when=move || !title().is_empty()><small class="muted">{title}</small></Show>
                </div>
                <div class="actions">
                    <Show when=move || can_change.get() == Some(true) && !is(Recorder::Gone)>
                        <Show when=move || is(Recorder::Recording)>
                            <button type="button" class="btn" on:click=move |_| wish.set(Some(Wish::Stop))>
                                {icon("stop")}"Stop"
                            </button>
                        </Show>
                        <button type="button" class="btn solid" on:click=move |_| wish.set(Some(Wish::StartNew))>
                            {icon("plus")}
                            {move || if is(Recorder::Stopped) { "Start recording" } else { "New recording" }}
                        </button>
                    </Show>
                    {more}
                </div>
            </header>
            <dl class="stats">{numbers}</dl>
            <Folder state=state wish=wish/>
        </section>
    }
}

#[component]
fn Folder(state: ShelfState, wish: RwSignal<Option<Wish>>) -> impl IntoView {
    let folder = state.part(|shelf| (shelf.folder.clone(), shelf.usual.clone()));
    let missing = state.part(|shelf| shelf.missing.clone());
    let room = state.part(|shelf| (shelf.room(), shelf.is_nearly_full()));
    let can_move = state.part(|shelf| shelf.can_move && shelf.recorder != Recorder::Gone);
    let change = move |_| {
        if let Some((folder, usual)) = folder.get_untracked() {
            wish.set(Some(Wish::ChangeFolder(folder, usual)));
        }
    };
    let warning = move || {
        missing.get().filter(|folder| !folder.is_empty()).map(|folder| {
            let text = format!("{folder} cannot be reached, so recordings go to the usual folder.");
            view! { <p class="banner" role="status">{icon("warn")}{text}</p> }
        })
    };
    view! {
        <div class="folder">
            {icon("folder")}
            <div class="grow">
                <span class="path mono">{move || folder.get().map(|(folder, _)| folder)}</span>
                <small class=move || if room.get().is_some_and(|(_, is_full)| is_full) { "warn-text" } else { "muted" }>
                    {move || room.get().map(|(text, _)| text)}
                </small>
            </div>
            <Show when=move || can_move.get() == Some(true)>
                <button type="button" class="btn" on:click=change>"Change folder"</button>
            </Show>
        </div>
        {warning}
    }
}
