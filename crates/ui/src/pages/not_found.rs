use leptos::prelude::*;

use crate::components::{icon, scene};
use crate::folder::{in_folder, use_path};
use crate::state::use_ctx;

#[component]
pub fn NotFound() -> impl IntoView {
    let ctx = use_ctx();
    let path = use_path();
    view! {
        <div class="page">
            <div class="screen inline">
                <div class="lost" inner_html=scene("gn")></div>
                <h1>"Page not found"</h1>
                <p>
                    "Nothing answers at "<code>{move || path.get()}</code>
                    ". The address may be mistyped, or the subsystem is not on this bench."
                </p>
                <div class="screen-buttons">
                    <a href=in_folder("/") class="btn solid">"Go to the bench"</a>
                    <button type="button" class="btn" on:click=move |_| ctx.shows_palette.set(true)>
                        {icon("search")}"Search"
                    </button>
                </div>
            </div>
        </div>
    }
}
