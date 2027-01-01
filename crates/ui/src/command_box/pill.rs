use leptos::prelude::*;

use crate::components::{icon, outcome_class};
use crate::state::{Topic, use_ctx};

/// What is left of the command box while it is small: opens it again. Says how
/// the last command went, so that a failure does not go unnoticed.
#[component]
pub fn Pill() -> impl IntoView {
    let ctx = use_ctx();
    let shown = Memo::new(move |_| {
        let draft = ctx.desk.draft.get();
        if !draft.trim().is_empty() {
            return ("mono", draft);
        }
        let sent = ctx.desk.last_sent.get().and_then(|id| {
            ctx.read(Topic::Activity, |ground| {
                let sent = ground.commands.get(id)?;
                Some((outcome_class(sent.outcome), format!("TC {}: {}", sent.count, sent.summary())))
            })
        });
        let usual = if ctx.view_only().is_some() { "Search" } else { "Command or search" };
        sent.unwrap_or(("", usual.into()))
    });
    view! {
        <button
            type="button"
            class=move || format!("cmd-pill {}", shown.get().0)
            aria-label="Open the command box"
            title="Open the command box"
            on:click=move |_| ctx.desk.ask_for_focus()
        >
            {icon("commands")}<span>{move || shown.get().1}</span><kbd class="desk">"/"</kbd>
        </button>
    }
}
