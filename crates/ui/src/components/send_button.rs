use std::time::Duration;

use leptos::prelude::*;

use super::icon;
use crate::state::use_ctx;

const HOLD: Duration = Duration::from_millis(900);

/// Button that acts on a click, or after a press and hold for critical
/// commands. Holding works with mouse, touch and the Enter or Space key.
#[component]
pub fn SendButton(
    #[prop(into)] is_critical: Signal<bool>,
    #[prop(into)] disabled: Signal<bool>,
    on_send: Callback<()>,
    /// It commands something, so it is off where one can only look.
    #[prop(default = true)]
    commands: bool,
    /// Round and without text, for tight places.
    #[prop(optional)]
    round: bool,
    /// Outlined, for a second choice.
    #[prop(optional)]
    quiet: bool,
    #[prop(default = "Send")] label: &'static str,
    #[prop(default = "up")] symbol: &'static str,
) -> impl IntoView {
    let ctx = use_ctx();
    let view_only = Memo::new(move |_| ctx.view_only().filter(|_| commands));
    let disabled = Signal::derive(move || disabled.get() || view_only.get().is_some());
    let is_holding = RwSignal::new(false);
    // Numbers each press, so that a timer from an earlier one does nothing.
    let press = StoredValue::new(0u32);
    let release = move || {
        press.update_value(|p| *p = p.wrapping_add(1));
        is_holding.set(false);
    };
    let begin = move || {
        if !is_critical.get_untracked() || disabled.get_untracked() || is_holding.get_untracked() {
            return;
        }
        release();
        is_holding.set(true);
        let mine = press.get_value();
        let finish = move || {
            // The button may be gone, or was let go, by the time this runs.
            if press.try_get_value() == Some(mine) {
                is_holding.set(false);
                if !disabled.get_untracked() {
                    on_send.run(());
                }
            }
        };
        set_timeout(finish, HOLD);
    };
    let text = move || match (is_critical.get(), is_holding.get()) {
        (false, _) => label.to_string(),
        (true, false) => format!("Hold to {}", label.to_lowercase()),
        (true, true) => "Keep holding".into(),
    };
    let click = move |_| {
        if !is_critical.get_untracked() {
            on_send.run(());
        }
    };
    let keydown = move |e: leptos::ev::KeyboardEvent| {
        if is_critical.get_untracked() && (e.key() == "Enter" || e.key() == " ") {
            e.prevent_default();
            if !e.repeat() {
                begin();
            }
        }
    };
    view! {
        <button
            type="button"
            class="send"
            class:round=round
            class:quiet=quiet
            class:critical=is_critical
            class:holding=is_holding
            disabled=disabled
            aria-label=text
            title=move || view_only.get().unwrap_or_else(text)
            on:click=click
            on:pointerdown=move |e| if e.button() == 0 { begin() }
            on:pointerup=move |_| release()
            on:pointerleave=move |_| release()
            on:pointercancel=move |_| release()
            on:contextmenu=move |e| e.prevent_default()
            on:blur=move |_| release()
            on:keydown=keydown
            on:keyup=move |_| release()
        >
            <span class="fill"></span>
            {move || icon(if is_critical.get() || view_only.get().is_some() { "lock" } else { symbol })}
            {(!round).then(|| view! { <span>{text}</span> })}
        </button>
    }
}
