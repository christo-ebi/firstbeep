//! The dialog that asks before anything is changed.

use leptos::html::Input;
use leptos::prelude::*;

use super::shelf::{Recording, ShelfState};
use crate::browser;
use crate::components::{SendButton, icon};
use crate::link::request;

/// What a person wants to do.
#[derive(Clone, PartialEq)]
pub enum Wish {
    StartNew,
    Stop,
    /// Holds the present folder and the usual one.
    ChangeFolder(String, String),
    Rename(Recording),
    Delete(Recording),
}

const RELOADS: &str = "Every open screen changes to it.";

impl Wish {
    fn title(&self) -> &'static str {
        match self {
            Wish::StartNew => "Start a new recording",
            Wish::Stop => "Stop recording",
            Wish::ChangeFolder(..) => "Change the folder",
            Wish::Rename(_) => "Name this recording",
            Wish::Delete(_) => "Delete this recording",
        }
    }

    fn text(&self) -> String {
        match self {
            Wish::StartNew => {
                format!("The present one is closed and stays in the list. Nothing is lost in between. {RELOADS}")
            }
            Wish::Stop => {
                "Telemetry and commands go on, but they are not kept, and are gone when a page is loaded again. \
                           If the recorder restarts, it records again."
                    .into()
            }
            Wish::ChangeFolder(..) => format!(
                "A new recording starts there. Earlier ones stay where they are, and are listed again when you go \
                 back to their folder. {RELOADS}"
            ),
            Wish::Rename(recording) => format!("From {}. The file keeps its name.", recording.begin()),
            Wish::Delete(recording) => {
                format!("{}, {} records. It cannot be brought back.", recording.label(), recording.records)
            }
        }
    }

    /// The button that does it.
    fn action(&self) -> &'static str {
        match self {
            Wish::StartNew => "Start",
            Wish::Stop => "Stop recording",
            Wish::ChangeFolder(..) => "Use this folder",
            Wish::Rename(_) => "Save",
            Wish::Delete(_) => "Delete",
        }
    }

    /// Name of the text field and what is in it at first.
    fn field(&self) -> Option<(&'static str, String)> {
        match self {
            Wish::StartNew => Some(("Name (optional)", String::new())),
            Wish::ChangeFolder(folder, _) => Some(("Folder on the computer that records", folder.clone())),
            Wish::Rename(recording) => Some(("Name", recording.title.clone())),
            Wish::Stop | Wish::Delete(_) => None,
        }
    }

    async fn carry_out(&self, text: String) -> Result<(), String> {
        let text = Some(text.into());
        match self {
            Wish::StartNew => request("POST", "/recordings/start", text).await,
            Wish::Stop => request("POST", "/recordings/stop", None).await,
            Wish::ChangeFolder(..) => request("POST", "/recordings/folder", text).await,
            Wish::Rename(recording) => request("POST", &format!("/recordings/{}/title", recording.name), text).await,
            Wish::Delete(recording) => request("DELETE", &format!("/recordings/{}", recording.name), None).await,
        }
    }
}

/// Shows while there is a wish.
#[component]
pub fn AskDialog(wish: RwSignal<Option<Wish>>, state: ShelfState) -> impl IntoView {
    let close = window_event_listener(leptos::ev::keydown, move |e| {
        if e.key() == "Escape" {
            wish.set(None);
        }
    });
    on_cleanup(move || close.remove());
    move || wish.get().map(|asked| view! { <Question asked=asked wish=wish state=state/> })
}

#[component]
fn Question(asked: Wish, wish: RwSignal<Option<Wish>>, state: ShelfState) -> impl IntoView {
    let field = asked.field();
    let text = RwSignal::new(field.as_ref().map(|(_, text)| text.clone()).unwrap_or_default());
    let problem = RwSignal::new(None::<String>);
    let is_busy = RwSignal::new(false);
    let input = NodeRef::<Input>::new();
    let is_delete = matches!(asked, Wish::Delete(_));
    let (title, about, action) = (asked.title(), asked.text(), asked.action());
    let usual = match &asked {
        Wish::ChangeFolder(folder, usual) if folder != usual => Some(usual.clone()),
        _ => None,
    };
    let go = Callback::new(move |()| {
        if is_busy.get_untracked() {
            return;
        }
        is_busy.set(true);
        problem.set(None);
        let (asked, text) = (asked.clone(), text.get_untracked());
        leptos::task::spawn_local(async move {
            let result = asked.carry_out(text).await;
            // The dialog may be closed by now.
            let _ = is_busy.try_set(false);
            match result {
                Err(why) => {
                    problem.try_set(Some(why));
                }
                // The page belongs to another recording from here on.
                Ok(()) if matches!(asked, Wish::StartNew | Wish::ChangeFolder(..)) => browser::reload(),
                Ok(()) => {
                    wish.try_set(None);
                    state.ask();
                }
            }
        });
    });
    Effect::new(move |_| {
        request_animation_frame(move || match input.try_get_untracked().flatten() {
            Some(input) => input.select(),
            None => browser::focus(".ask .cancel"),
        });
    });
    let field = field.map(|(label, _)| {
        view! {
            <label class="ask-field">
                <span>{label}</span>
                <input
                    node_ref=input
                    type="text"
                    spellcheck="false"
                    autocomplete="off"
                    prop:value=move || text.get()
                    on:input=move |e| text.set(event_target_value(&e))
                    on:keydown=move |e| if e.key() == "Enter" { go.run(()) }
                />
            </label>
        }
    });
    let usual = usual.map(|usual| {
        view! {
            <button type="button" class="link" on:click=move |_| text.set(usual.clone())>"Use the usual folder"</button>
        }
    });
    let why = move || problem.get().map(|why| view! { <p class="banner" role="alert">{icon("warn")}{why}</p> });
    view! {
        <div class="scrim" on:click=move |_| wish.set(None)></div>
        <div class="dialog ask" role="dialog" aria-modal="true" aria-label=title>
            <h1>{title}</h1>
            <p class="muted">{about}</p>
            {field}
            {usual}
            {why}
            <div class="ask-actions">
                <button type="button" class="btn cancel" on:click=move |_| wish.set(None)>"Cancel"</button>
                <SendButton commands=false is_critical=is_delete disabled=is_busy on_send=go label=action symbol="ok"/>
            </div>
        </div>
    }
}
