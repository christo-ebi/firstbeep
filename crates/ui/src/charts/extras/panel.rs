use leptos::prelude::*;

use crate::components::{Help, icon};

/// A part below the chart: its name, how to read it, and a button to close it.
#[component]
pub fn Panel(
    title: &'static str,
    /// For the explanation, and for the stylesheet.
    id: &'static str,
    help: &'static str,
    on_close: impl Fn() + 'static,
    children: Children,
) -> impl IntoView {
    view! {
        <section class=format!("chart-panel p-{id}") aria-label=title>
            <header>
                <b>{title}</b>
                <Help id=format!("help-chart-{id}") title=title><p>{help}</p></Help>
                <span class="grow"></span>
                <button
                    type="button"
                    class="icon-btn small"
                    aria-label=format!("Close {title}")
                    on:click=move |_| on_close()
                >
                    {icon("close")}
                </button>
            </header>
            {children()}
        </section>
    }
}
