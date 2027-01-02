use firstbeep_cards::panels;
use firstbeep_core::format;
use firstbeep_core::mission::Param;
use leptos::ev::PointerEvent;
use leptos::prelude::*;
use wasm_bindgen::JsCast;

use super::panel::Panel;
use crate::cards::drawing;
use crate::charts::view::ChartView;
use crate::state::extras::Extra;
use crate::state::{Topic, use_ctx};

const HELP: &str = "All there is on record, from the oldest value to now. Yellow and red show when the value was out of \
                    its limits. The frame is what the chart shows: click or drag to move it.";

/// All there is on record in one strip. Moves the chart.
#[component]
pub fn Overview(param: Param, view: ChartView) -> impl IntoView {
    let ctx = use_ctx();
    // A strip of hours changes slowly.
    let moment = ctx.memo(Topic::Values, |ground| ground.history.last_t() as i64 / 5);
    let found = Memo::new(move |_| {
        moment.get();
        ctx.peek(|ground| panels::overview(&ground.history, param))
    });
    let edges = move || found.with(|(window, _)| (window.from, window.to));
    let frame = move || {
        let (from, to) = edges();
        let (t0, t1) = view.window.get().edges(to);
        let percent = |t: f64| ((t - from) / (to - from) * 100.0).clamp(0.0, 100.0);
        format!("left:{:.2}%;width:max({:.2}%, 6px)", percent(t0), percent(t1) - percent(t0))
    };
    let is_dragging = StoredValue::new(false);
    let go = move |e: &PointerEvent| {
        let place = e.current_target().and_then(|t| t.dyn_into::<web_sys::Element>().ok());
        let Some(place) = place.map(|place| place.get_bounding_client_rect()) else { return };
        let part = (f64::from(e.client_x()) - place.left()) / place.width().max(1.0);
        let (from, to) = untrack(edges);
        view.center(from + (to - from) * part.clamp(0.0, 1.0));
    };
    let down = move |e: PointerEvent| {
        if let Some(target) = e.current_target().and_then(|t| t.dyn_into::<web_sys::Element>().ok()) {
            let _ = target.set_pointer_capture(e.pointer_id());
        }
        is_dragging.set_value(true);
        go(&e);
    };
    let begin = move || format::hhmm(edges().0);
    let extras = ctx.settings.extras;
    view! {
        <Panel title="Overview" id="overview" help=HELP on_close=move || extras.update(|own| own.toggle(Extra::Overview))>
            <div
                class="overview"
                on:pointerdown=down
                on:pointermove=move |e| if is_dragging.get_value() { go(&e) }
                on:pointerup=move |_| is_dragging.set_value(false)
                on:pointercancel=move |_| is_dragging.set_value(false)
            >
                {move || found.with(|(_, picture)| drawing(picture))}
                <i style=frame></i>
            </div>
            <div class="row num faint"><span>{begin}</span><span>"Now"</span></div>
        </Panel>
    }
}
