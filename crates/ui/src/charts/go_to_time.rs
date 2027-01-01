use firstbeep_core::format;
use firstbeep_core::mission::Subsystem;
use leptos::html::Div;
use leptos::prelude::*;

use super::live_edge;
use crate::components::{icon, place_popover};
use crate::state::{Topic, use_ctx};

const EVENTS_SHOWN: usize = 12;

/// Button and panel to go to a moment.
#[component]
pub fn GoToTime(
    #[prop(into)] subsystems: Signal<Vec<Subsystem>>,
    on_go: Callback<f64>,
    /// Looks like a link instead of a button.
    is_link: bool,
) -> impl IntoView {
    let ctx = use_ctx();
    let popover = NodeRef::<Div>::new();
    let text = RwSignal::new(String::new());
    let mistake = RwSignal::new(None::<String>);
    let go = move |t: f64| {
        text.set(String::new());
        mistake.set(None);
        if let Some(popover) = popover.get_untracked() {
            let _ = popover.hide_popover();
        }
        on_go.run(t);
    };
    let submit = move |e: leptos::ev::SubmitEvent| {
        e.prevent_default();
        let start = ctx.peek(|ground| ground.history.first_t());
        match format::parse_moment(&text.get_untracked(), live_edge(), start) {
            Ok(t) => go(t),
            Err(what) => mistake.set(Some(what)),
        }
    };
    let events = ctx.memo(Topic::Activity, move |ground| {
        let subsystems = subsystems.get();
        let start = ground.history.first_t();
        let ours = ground
            .events
            .iter()
            .rev()
            .filter(|e| e.app.is_some_and(|a| subsystems.contains(&a.subsystem)) && e.t >= start);
        ours.take(EVENTS_SHOWN).cloned().collect::<Vec<_>>()
    });
    let is_wrong = move || mistake.with(Option::is_some);
    let start = ctx.memo(Topic::Values, |ground| ground.history.first_t());
    let hint = move || {
        let usual = || format!("Or type 10m ago. Data starts at {}.", format::clock(start.get()));
        mistake.get().unwrap_or_else(usual)
    };
    let rows = move || {
        let row = |e: firstbeep_core::ground::Event| {
            view! {
                <button type="button" class="moment" on:click=move |_| go(e.t)>
                    <time class="num">{format::clock(e.t)}</time>
                    <span class="grow">{e.text}</span>
                    <small class="mono faint">{e.app.map(|a| a.subsystem.key)}</small>
                </button>
            }
        };
        events.get().into_iter().map(row).collect_view()
    };
    view! {
        <button
            type="button"
            class=if is_link { "link" } else { "btn" }
            popovertarget="go-time"
            on:click=move |e| place_popover(&e, &popover)
        >
            {(!is_link).then(|| icon("clock"))}"Go to time"
        </button>
        <div node_ref=popover id="go-time" popover="auto" class="pop time-pop">
            <form on:submit=submit>
                <label class="arg">
                    <span>"Time (UTC)"</span>
                    <span class="time-in">
                        <span class="num-in" class:bad=is_wrong>
                            <input
                                type="text"
                                autofocus
                                placeholder="05:19:29"
                                autocomplete="off"
                                aria-invalid=move || is_wrong().to_string()
                                prop:value=move || text.get()
                                on:input=move |e| {
                                    text.set(event_target_value(&e));
                                    mistake.set(None);
                                }
                            />
                        </span>
                        <button type="submit" class="btn solid">"Go"</button>
                    </span>
                    <small class:alarm-text=is_wrong role="status">{hint}</small>
                </label>
            </form>
            <Show when=move || events.with(|e| !e.is_empty())>
                <p class="nav-label">"Recent events on these subsystems"</p>
                <div class="scroll">{rows}</div>
            </Show>
        </div>
    }
}
