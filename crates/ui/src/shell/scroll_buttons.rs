use leptos::prelude::*;
use web_sys::{ScrollBehavior, ScrollToOptions};

use crate::browser;
use crate::components::icon;
use crate::state::use_ctx;

/// Pixels from an end at which its button disappears.
const NEAR: f64 = 160.0;

fn page_height() -> f64 {
    document().document_element().map_or(0.0, |root| f64::from(root.scroll_height()))
}

fn scroll_to(top: f64) {
    let options = ScrollToOptions::new();
    options.set_top(top);
    options.set_behavior(if browser::prefers_calm() { ScrollBehavior::Auto } else { ScrollBehavior::Smooth });
    window().scroll_to_with_scroll_to_options(&options);
}

/// Jump to the top or bottom of long pages. Each button shows only when there
/// is somewhere to go.
#[component]
pub fn ScrollButtons() -> impl IntoView {
    let can_scroll = RwSignal::new((false, false));
    let measure = move || {
        let above = window().scroll_y().unwrap_or(0.0);
        let below = page_height() - browser::window_size().1 - above;
        let now = (above > NEAR, below > NEAR);
        if can_scroll.get_untracked() != now {
            can_scroll.set(now);
        }
    };
    let listener = window_event_listener(leptos::ev::scroll, move |_| measure());
    on_cleanup(move || listener.remove());
    // Pages also grow and shrink without scrolling.
    let now = use_ctx().now;
    Effect::new(move |_| {
        now.track();
        measure();
    });
    let button = |shows: Signal<bool>, label: &'static str, symbol: &'static str, go: fn()| {
        view! {
            <button
                type="button"
                class:show=shows
                tabindex=move || if shows.get() { "0" } else { "-1" }
                aria-label=label
                title=label
                on:click=move |_| go()
            >
                {icon(symbol)}
            </button>
        }
    };
    let up = Signal::derive(move || can_scroll.get().0);
    let down = Signal::derive(move || can_scroll.get().1);
    view! {
        <div class="jump">
            {button(up, "Scroll to top", "up", || scroll_to(0.0))}
            {button(down, "Scroll to bottom", "arrow-down", || scroll_to(page_height()))}
        </div>
    }
}
