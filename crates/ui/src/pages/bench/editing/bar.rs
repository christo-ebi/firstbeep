use leptos::prelude::*;

use super::Draft;
use crate::components::icon;
use crate::state::{save_bench, use_ctx};

/// Keeps the arrangement, or forgets it. In sight however long the page is.
#[component]
pub fn EditBar(draft: Draft) -> impl IntoView {
    let ctx = use_ctx();
    let problem = RwSignal::new(None::<String>);
    let is_busy = RwSignal::new(false);
    let count = Memo::new(move |_| draft.items.with(Vec::len));
    let save = move |_| {
        is_busy.set(true);
        problem.set(None);
        let layout = untrack(|| draft.layout());
        leptos::task::spawn_local(async move {
            let result = save_bench(ctx, layout).await;
            // The page may be gone by now.
            let _ = is_busy.try_set(false);
            match result {
                Ok(()) => {
                    draft.is_on.try_set(false);
                }
                Err(why) => {
                    problem.try_set(Some(why));
                }
            }
        });
    };
    view! {
        <div class="edit-bar" class:aside=move || draft.drag.dragged().is_some()>
            {move || problem.get().map(|why| view! { <p class="banner" role="alert">{icon("warn")}{why}</p> })}
            <div class="grow">
                <b class="num">{move || format!("{} cards", count.get())}</b>
                <small class="muted">"Saved in bench.kdl next to the mission file, for every screen."</small>
            </div>
            <button type="button" class="link" on:click=move |_| draft.reset()>"Reset"</button>
            <button type="button" class="btn" disabled=move || draft.is_full() on:click=move |_| draft.add()>
                {icon("plus")}"Add a card"
            </button>
            <button type="button" class="btn" on:click=move |_| draft.is_on.set(false)>"Cancel"</button>
            <button type="button" class="btn solid" disabled=move || is_busy.get() || count.get() == 0 on:click=save>
                "Save"
            </button>
        </div>
    }
}
