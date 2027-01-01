//! Asks who it is, before anything else is shown.

use leptos::ev::{KeyboardEvent, SubmitEvent};
use leptos::html::Input;
use leptos::prelude::*;

use super::APP_NAME;
use super::sidebar::logo;
use crate::browser;
use crate::components::{icon, scene};
use crate::link::sign_in;

/// How far it is. The drawing over the form shows it as well.
#[derive(Clone, PartialEq)]
enum Progress {
    Waiting,
    Asking,
    Refused(String),
    /// The page is about to start anew.
    Done,
}

/// Stands in place of the app. `has_ended` says that someone was signed in here.
#[component]
pub fn SignIn(has_ended: bool) -> impl IntoView {
    let (name, password) = (NodeRef::<Input>::new(), NodeRef::<Input>::new());
    let progress = RwSignal::new(Progress::Waiting);
    let is_busy = move || progress.with(|p| matches!(p, Progress::Asking | Progress::Done));
    let submit = move |e: SubmitEvent| {
        e.prevent_default();
        // Read only now, because password managers fill in fields without a word.
        let (Some(name), Some(field)) = (name.get_untracked(), password.get_untracked()) else { return };
        if untrack(is_busy) {
            return;
        }
        progress.set(Progress::Asking);
        leptos::task::spawn_local(async move {
            match sign_in(&name.value(), &field.value()).await {
                Ok(()) => {
                    progress.set(Progress::Done);
                    // Everything starts anew, as the user who has just signed in.
                    browser::reload();
                }
                Err(why) => {
                    progress.set(Progress::Refused(why));
                    field.select();
                }
            }
        });
    };
    Effect::new(move |_| {
        if let Some(name) = name.get() {
            let _ = name.focus();
        }
    });
    let class = move || {
        let state = progress.with(|p| match p {
            Progress::Waiting => "",
            Progress::Asking => "asking",
            Progress::Refused(_) => "refused",
            Progress::Done => "asking done",
        });
        format!("sign-in {state}")
    };
    let why = move || match progress.get() {
        Progress::Refused(why) => Some(view! { <p class="banner" role="alert">{icon("warn")}{why}</p> }),
        _ => None,
    };
    let button = move || match progress.get() {
        Progress::Asking => view! { <i class="spin"></i>"Signing in" }.into_any(),
        Progress::Done => view! { {icon("ok")}"Signed in" }.into_any(),
        _ => view! { "Sign in"{icon("forward")} }.into_any(),
    };
    view! {
        <main class=class>
            <div inner_html=scene("gs")></div>
            <form class="card" on:submit=submit>
                <header>
                    <h1>{logo()}{APP_NAME}</h1>
                    <p class="muted">
                        {if has_ended { "Your session has ended. Sign in to go on." } else { "Sign in to go on." }}
                    </p>
                </header>
                <div class="ask-field">
                    <label for="sign-in-name">"Name"</label>
                    <div class="lined">
                        {icon("person")}
                        <input
                            node_ref=name
                            id="sign-in-name"
                            type="text"
                            name="username"
                            autocomplete="username"
                            autocapitalize="none"
                            spellcheck="false"
                            required
                        />
                    </div>
                </div>
                <PasswordField field=password/>
                {why}
                <button type="submit" class="btn solid" disabled=is_busy>{button}</button>
            </form>
        </main>
    }
}

/// Can show what is typed, and warns of capital letters, which nobody would see.
#[component]
fn PasswordField(field: NodeRef<Input>) -> impl IntoView {
    let is_shown = RwSignal::new(false);
    let has_caps = RwSignal::new(false);
    let look_at_caps = move |e: KeyboardEvent| has_caps.set(e.get_modifier_state("CapsLock"));
    view! {
        <div class="ask-field">
            <label for="sign-in-password">"Password"</label>
            <div class="lined">
                {icon("lock")}
                <input
                    node_ref=field
                    id="sign-in-password"
                    type=move || if is_shown.get() { "text" } else { "password" }
                    name="password"
                    autocomplete="current-password"
                    autocapitalize="none"
                    spellcheck="false"
                    required
                    on:keydown=look_at_caps
                    on:keyup=look_at_caps
                />
                <button
                    type="button"
                    class="icon-btn"
                    aria-label="Show what is typed"
                    title=move || if is_shown.get() { "Hide" } else { "Show" }
                    aria-pressed=move || is_shown.get().to_string()
                    on:click=move |_| is_shown.update(|shown| *shown = !*shown)
                >
                    {move || icon(if is_shown.get() { "eye-off" } else { "eye" })}
                </button>
            </div>
            {move || has_caps.get().then(|| view! { <small role="status">{icon("up")}"Caps Lock is on"</small> })}
        </div>
    }
}
