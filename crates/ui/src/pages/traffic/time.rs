//! Which time the page shows: the last minutes, or some earlier ones. Everything
//! on the page follows, not only the chart.

use firstbeep_core::format;
use firstbeep_core::ground::Ground;
use firstbeep_core::mission::Subsystem;
use firstbeep_core::traffic::{TrafficView, Window};
use leptos::ev::{PointerEvent, WheelEvent};
use leptos::prelude::*;
use wasm_bindgen::JsCast;

use super::Filters;
use crate::charts::GoToTime;
use crate::components::icon;
use crate::state::Topic;

/// Pixels that count as a drag, and not as a click or a tap.
const DRAG_FROM: f64 = 6.0;
/// How far the wheel turns for one step of zoom.
const WHEEL_STEP: f64 = 100.0;

/// Where the time shown can end: first and last moment.
fn limits(ground: &Ground, window: Window) -> (f64, f64) {
    let last = ground.history.last_t();
    let oldest = ground.traffic.start().max(last - window.kept());
    ((oldest + window.seconds() as f64).min(last), last)
}

/// The end of the time shown after going there. None is the present.
fn end_at(wanted: f64, (first, last): (f64, f64)) -> Option<f64> {
    (wanted < last).then(|| wanted.max(first)).filter(|end| *end < last)
}

impl Filters {
    /// The traffic of the time that is shown.
    pub(super) fn view(self, ground: &Ground) -> TrafficView<'_> {
        let end = self.end.get().unwrap_or_else(|| ground.history.last_t());
        TrafficView::new(&ground.traffic, self.window.get(), end)
    }

    /// The moment that the time shown ends at.
    pub(super) fn shown_end(self) -> f64 {
        self.end.get_untracked().unwrap_or_else(|| self.ctx.peek(|ground| ground.history.last_t()))
    }

    fn set_end(self, wanted: f64) {
        let window = self.window.get_untracked();
        self.end.set(end_at(wanted, self.ctx.peek(|ground| limits(ground, window))));
    }

    /// Moves by so many seconds. Moving up to the present goes live.
    fn shift(self, seconds: f64) {
        self.set_end(self.shown_end() + seconds);
    }

    /// Shows another length of time, around the same middle unless it is live.
    pub(super) fn show(self, window: Window) {
        let more = window.seconds() as f64 - self.window.get_untracked().seconds() as f64;
        self.window.set(window);
        if self.end.get_untracked().is_some() {
            self.set_end(self.shown_end() + more / 2.0);
        }
    }

    fn zoom(self, out: bool) {
        if let Some(window) = self.window.get_untracked().next(out) {
            self.show(window);
        }
    }

    /// Shows the time around a moment. Long ago, only minutes were kept.
    fn jump_to(self, t: f64) {
        let last = self.ctx.peek(|ground| ground.history.last_t());
        if last - t > self.window.get_untracked().kept() {
            self.window.set(Window::OneHour);
        }
        self.set_end(t + self.window.get_untracked().seconds() as f64 / 2.0);
    }
}

/// Zoom, earlier, later, and back to the present.
#[component]
pub(super) fn TimeButtons(filters: Filters) -> impl IntoView {
    let is_live = Memo::new(move |_| filters.end.get().is_none());
    let is_first = filters.ctx.memo(Topic::Values, move |ground| {
        let (first, last) = limits(ground, filters.window.get());
        filters.end.get().unwrap_or(last) <= first
    });
    let half = move || filters.window.get_untracked().seconds() as f64 / 2.0;
    let button = move |label: &'static str, symbol: &'static str, is_off: Signal<bool>, press: Callback<()>| {
        view! {
            <button type="button" aria-label=label title=label disabled=is_off on:click=move |_| press.run(())>
                {icon(symbol)}
            </button>
        }
    };
    let cannot_zoom = move |out: bool| Signal::derive(move || filters.window.get().next(out).is_none());
    let subsystems = Signal::derive(|| Subsystem::all().collect::<Vec<_>>());
    view! {
        <div class="time-buttons">
            <div class="seg" role="group" aria-label="Move through time">
                {button("Zoom out", "minus", cannot_zoom(true), Callback::new(move |()| filters.zoom(true)))}
                {button("Zoom in", "plus", cannot_zoom(false), Callback::new(move |()| filters.zoom(false)))}
                {button("Earlier", "back", is_first.into(), Callback::new(move |()| filters.shift(-half())))}
                {button("Later", "forward", is_live.into(), Callback::new(move |()| filters.shift(half())))}
            </div>
            <GoToTime subsystems=subsystems on_go=Callback::new(move |t| filters.jump_to(t)) is_link=false/>
        </div>
    }
}

/// Says that the page shows an earlier time, which must not pass for the present.
#[component]
pub(super) fn NotLive(filters: Filters) -> impl IntoView {
    let range = move || {
        let (end, window) = (filters.end.get()?, filters.window.get());
        Some(format!("{} to {} UTC", format::clock(end - window.seconds() as f64), format::clock(end)))
    };
    move || {
        range().map(|range| {
            view! {
                <div class="not-live enter" role="status">
                    <span class="chip warn">{icon("clock")}"Not live"</span>
                    <span class="num">{range}</span>
                    <button type="button" class="btn" on:click=move |_| filters.end.set(None)>
                        {icon("play")}"Live"
                    </button>
                </div>
            }
        })
    }
}

/// Dragging and the wheel on the chart.
#[derive(Clone, Copy)]
pub(super) struct Drag {
    filters: Filters,
    /// Where it began, in pixels, and the end of the time shown then.
    from: StoredValue<Option<(f64, f64)>>,
    pub(super) is_on: RwSignal<bool>,
    turned: StoredValue<f64>,
}

impl Drag {
    pub(super) fn new(filters: Filters) -> Drag {
        let (from, turned) = (StoredValue::new(None), StoredValue::new(0.0));
        Drag { filters, from, is_on: RwSignal::new(false), turned }
    }

    fn seconds_per_pixel(self, width: f64) -> f64 {
        self.filters.window.get_untracked().seconds() as f64 / width.max(1.0)
    }

    pub(super) fn down(self, e: &PointerEvent) {
        if e.button() == 0 {
            self.from.set_value(Some((f64::from(e.client_x()), self.filters.shown_end())));
        }
    }

    pub(super) fn moved(self, e: &PointerEvent) {
        let Some((x, end)) = self.from.get_value() else { return };
        let Some(chart) = element(e.current_target()) else { return };
        let way = x - f64::from(e.client_x());
        if !self.is_on.get_untracked() {
            if way.abs() < DRAG_FROM {
                return;
            }
            self.is_on.set(true);
            // Keeps the drag when the pointer leaves the chart.
            let _ = chart.set_pointer_capture(e.pointer_id());
        }
        self.filters.set_end(end + way * self.seconds_per_pixel(f64::from(chart.client_width())));
    }

    pub(super) fn up(self) {
        self.from.set_value(None);
        self.is_on.set(false);
    }

    pub(super) fn wheel(self, e: &WheelEvent) {
        if e.ctrl_key() || e.meta_key() {
            e.prevent_default();
            let turned = self.turned.get_value() + e.delta_y();
            if turned.abs() < WHEEL_STEP {
                return self.turned.set_value(turned);
            }
            self.turned.set_value(0.0);
            self.filters.zoom(turned > 0.0);
        } else if e.delta_x().abs() > e.delta_y().abs() {
            e.prevent_default();
            let Some(chart) = element(e.current_target()) else { return };
            self.filters.shift(e.delta_x() * self.seconds_per_pixel(f64::from(chart.client_width())));
        }
    }
}

fn element(target: Option<web_sys::EventTarget>) -> Option<web_sys::Element> {
    target.and_then(|target| target.dyn_into().ok())
}

#[cfg(test)]
mod tests {
    use super::end_at;

    #[test]
    fn time_stays_within_what_was_kept_and_ends_live() {
        let limits = (1_300.0, 4_600.0);
        assert_eq!(
            [2_000.0, 0.0, 4_600.0, 9_000.0].map(|t| end_at(t, limits)),
            [Some(2_000.0), Some(1_300.0), None, None]
        );
        // A session that is shorter than the window has only the present.
        assert_eq!(end_at(10.0, (500.0, 500.0)), None);
    }
}
