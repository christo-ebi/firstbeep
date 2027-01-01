//! Small pieces used on several pages.

mod command_status;
mod events;
mod health;
mod help;
mod icon;
mod links;
mod param_menu;
mod report_link;
mod reports_help;
mod scene;
mod scope;
mod send_button;
mod spark;
mod view_only;

pub use command_status::{StartedBy, destination, outcome_class, stage_dots, step_mark, step_rows};
pub use events::{EventPanel, EventRow, event_symbol, severity_class};
pub use health::{HealthChip, LimitBar, LimitHelp, health_class, health_text_class};
pub use help::{Help, place_by_id, place_popover};
pub use icon::icon;
pub use links::{EventTime, TimeLink, go_to_param, param_at, param_href, subsystem_href};
pub use param_menu::ParamMenu;
pub use report_link::report_link;
pub use reports_help::ReportsHelp;
pub use scene::scene;
pub use scope::{ScopePills, app_tag, scope_of};
pub use send_button::SendButton;
pub use spark::Spark;
pub use view_only::ViewOnlyNote;

use leptos::prelude::*;

#[component]
pub fn PageHead(title: &'static str, #[prop(into)] text: String) -> impl IntoView {
    view! { <header class="page-head"><h1>{title}</h1><p>{text}</p></header> }
}

/// A search field bound to `text`.
#[component]
pub fn SearchField(text: RwSignal<String>, label: &'static str) -> impl IntoView {
    view! {
        <label class="field-search">
            {icon("search")}
            <input
                type="search"
                placeholder=label
                aria-label=label
                prop:value=move || text.get()
                on:input=move |e| text.set(event_target_value(&e))
            />
        </label>
    }
}

/// One button of a group in which one is chosen.
#[component]
pub fn Choice(
    #[prop(into)] is_on: Signal<bool>,
    on_choose: impl Fn() + 'static,
    #[prop(optional, into)] title: Option<String>,
    children: Children,
) -> impl IntoView {
    view! {
        <button
            type="button"
            title=title
            class:on=is_on
            aria-pressed=move || is_on.get().to_string()
            on:click=move |_| on_choose()
        >
            {children()}
        </button>
    }
}

/// A row with a tick box, for lists in popovers.
#[component]
pub fn TickRow(
    #[prop(into)] is_on: Signal<bool>,
    on_toggle: impl Fn() + 'static,
    #[prop(into, default = Signal::from(false))] disabled: Signal<bool>,
    children: Children,
) -> impl IntoView {
    view! {
        <button
            type="button"
            class="pick"
            role="checkbox"
            aria-checked=move || is_on.get().to_string()
            disabled=disabled
            on:click=move |_| on_toggle()
        >
            <i class="box" class:on=is_on>{icon("ok")}</i>
            {children()}
        </button>
    }
}

/// Whether every word of a search is in the text.
pub fn matches(search: &str, text: &str) -> bool {
    let text = text.to_lowercase();
    search.to_lowercase().split_whitespace().all(|word| text.contains(word))
}
