use firstbeep_core::language::{Action, Completion};
use firstbeep_core::mission::{Health, Param};
use leptos::prelude::*;

use super::BoxState;
use crate::components::health_class;
use crate::state::{Topic, use_ctx};

/// The list above the input field.
#[component]
pub fn Suggestions(state: BoxState, on_take: Callback<Completion>) -> impl IntoView {
    let rows = move || {
        let row = |(i, item)| view! { <Row state=state row=i item=item on_take=on_take/> };
        state.suggestions.get().into_iter().enumerate().map(row).collect_view()
    };
    view! {
        <Show when=move || state.is_open.get() && state.suggestions.with(|list| !list.is_empty())>
            <ul class="suggest" role="listbox" aria-label="Suggestions">{rows}</ul>
        </Show>
    }
}

#[component]
fn Row(state: BoxState, row: usize, item: Completion, on_take: Callback<Completion>) -> impl IntoView {
    // Marked only if Enter would take it.
    let is_marked = move || state.marked.get() == row && (state.has_moved.get() || state.entry.with(Result::is_err));
    let point = move |_| {
        if state.marked.get_untracked() != row || !state.has_moved.get_untracked() {
            state.marked.set(row);
            state.has_moved.set(true);
        }
    };
    let is_text = matches!(item.action, Action::Insert(_));
    let Completion { label, detail, tag, param, .. } = item.clone();
    let tag = (!tag.is_empty()).then(|| view! { <span class="tag" class:plain=tag != "Critical">{tag}</span> });
    view! {
        <li
            role="option"
            aria-selected=move || is_marked().to_string()
            class:on=is_marked
            on:pointerdown=move |e| e.prevent_default()
            on:click=move |_| on_take.run(item.clone())
            on:pointermove=point
        >
            <span class:mono=is_text>{label}</span>
            <span class="muted grow">{detail}</span>
            {param.map(|param| view! { <LiveValue param=param/> })}
            {tag}
        </li>
    }
}

#[component]
fn LiveValue(param: Param) -> impl IntoView {
    let ctx = use_ctx();
    let value = ctx.last_value(param);
    let health = ctx.memo(Topic::Values, move |ground| ground.health.of(param));
    let class = move || match health.get() {
        Health::Nominal => "num live-text".to_string(),
        other => format!("num {}-text", health_class(other)),
    };
    view! { <b class=class>{move || param.text(value.get())}</b> }
}
