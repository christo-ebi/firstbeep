use leptos::prelude::*;

use crate::components::{icon, param_href};
use crate::folder::in_folder;
use crate::state::use_ctx;

/// Raised alerts, on every page.
#[component]
pub fn Toasts() -> impl IntoView {
    let desk = use_ctx().desk;
    view! {
        <div class="toasts" role="alert">
            <For
                each=move || desk.toasts.get()
                key=|toast| toast.id
                children=move |toast| {
                    let dismiss = move |_| desk.dismiss_toast(toast.id);
                    view! {
                        <div class="toast">
                            {icon("warn")}
                            <span class="grow">
                                {toast.param.map(|_| view! { <b>"Alert"</b> })}<span>{toast.text}</span>
                            </span>
                            {toast
                                .param
                                .map(|param| {
                                    view! { <a href=in_folder(&param_href(param)) class="link" on:click=dismiss>"Open"</a> }
                                })}
                            <button
                                type="button"
                                class="icon-btn small"
                                aria-label="Dismiss"
                                on:click=dismiss
                            >
                                {icon("close")}
                            </button>
                        </div>
                    }
                }
            />
        </div>
    }
}
