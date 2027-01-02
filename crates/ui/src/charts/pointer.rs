//! Mouse, touch and keyboard on a chart.
//!
//! - Pointing reads values. Clicking a damaged or missing mark opens it.
//! - Dragging selects a time to zoom to. With Shift or the middle button, and
//!   with one finger, it moves the chart.
//! - Two fingers, and Ctrl with the wheel, zoom.

use leptos::ev::{KeyboardEvent, PointerEvent, WheelEvent};
use leptos::prelude::*;
use leptos_router::NavigateOptions;
use leptos_router::hooks::use_navigate;
use wasm_bindgen::{JsCast, JsValue};
use web_sys::Element;

use super::packet_bars::{FlawMark, apps_of, bar_line, flaw_at};
use super::scale::TimeScale;
use super::smooth::bucket_mid;
use super::view::ChartView;
use super::window::DEFAULT_SPAN;
use crate::browser;
use crate::folder::in_folder;
use crate::state::{ChartLine, Ctx};

/// Pixels a press may move and still be a click.
const CLICK_MOVES: f64 = 6.0;
/// Shortest drag that selects something, in pixels.
const SHORTEST_DRAG: f64 = 8.0;
/// How far beside a mark a click still counts, in pixels.
const MOUSE_REACH: f64 = 6.0;
const FINGER_REACH: f64 = 16.0;

type Navigate = Box<dyn Fn(&str, NavigateOptions)>;

/// A press that may become a click.
#[derive(Clone, Copy)]
struct Press {
    pointer: i32,
    x: f64,
    y: f64,
}

#[derive(Clone, Copy)]
pub struct Pointer {
    ctx: Ctx,
    view: ChartView,
    lines: Signal<Vec<ChartLine>>,
    time: RwSignal<TimeScale>,
    is_compact: bool,
    navigate: StoredValue<Navigate, LocalStorage>,
    /// Start and present end of a selection, in pixels.
    drag: RwSignal<Option<(f64, f64)>>,
    /// Mark under the mouse.
    pub flaw: RwSignal<Option<FlawMark>>,
    press: StoredValue<Option<Press>>,
    /// Last position while the mouse moves the chart.
    panning: StoredValue<Option<f64>>,
    /// Fingers on the chart, with their positions.
    fingers: StoredValue<Vec<(i32, f64)>>,
}

fn position(e: &PointerEvent) -> (f64, f64) {
    (f64::from(e.offset_x()), f64::from(e.offset_y()))
}

fn is_mouse(e: &PointerEvent) -> bool {
    e.pointer_type() == "mouse"
}

impl Pointer {
    pub fn new(
        ctx: Ctx,
        view: ChartView,
        lines: Signal<Vec<ChartLine>>,
        time: RwSignal<TimeScale>,
        is_compact: bool,
    ) -> Pointer {
        let navigate = use_navigate();
        Pointer {
            ctx,
            view,
            lines,
            time,
            is_compact,
            navigate: StoredValue::new_local(Box::new(move |to, options| navigate(to, options))),
            drag: RwSignal::new(None),
            flaw: RwSignal::new(None),
            press: StoredValue::new(None),
            panning: StoredValue::new(None),
            fingers: StoredValue::new(vec![]),
        }
    }

    /// Left and right edge of the time being selected, in pixels.
    pub fn selection(self) -> Option<(f64, f64)> {
        self.drag.get().map(|(a, b)| (a.min(b), a.max(b))).filter(|(a, b)| b - a > 3.0)
    }

    pub fn is_dragging(self) -> bool {
        self.drag.with(Option::is_some)
    }

    fn scale(self) -> TimeScale {
        self.time.get_untracked()
    }

    fn read_time(self, t: f64) {
        let time = self.scale();
        if time.plot_width > 0.0 {
            self.view.hover.set(Some(time.clamp(bucket_mid(time.clamp(t), time.bucket))));
        }
    }

    pub fn down(self, e: &PointerEvent) {
        let (x, y) = position(e);
        let is_plain = e.button() == 0 && !e.shift_key() && self.fingers.with_value(Vec::is_empty);
        self.press.set_value(is_plain.then_some(Press { pointer: e.pointer_id(), x, y }));
        if let Some(target) = e.target().and_then(|t| t.dyn_into::<Element>().ok()) {
            // Keeps the drag when the mouse leaves the chart.
            let _ = target.set_pointer_capture(e.pointer_id());
        }
        if !is_mouse(e) && self.view.is_measuring() {
            // One finger measures as the mouse does.
            self.drag.set(Some((x, x)));
            self.read_time(self.scale().time_at(x));
        } else if !is_mouse(e) {
            self.fingers.update_value(|fingers| {
                fingers.retain(|(id, _)| *id != e.pointer_id());
                fingers.push((e.pointer_id(), x));
            });
            self.read_time(self.scale().time_at(x));
        } else if e.button() == 1 || (e.button() == 0 && e.shift_key()) {
            e.prevent_default();
            self.panning.set_value(Some(x));
        } else if e.button() == 0 {
            self.drag.set(Some((x, x)));
        }
    }

    pub fn moved(self, e: &PointerEvent) {
        let (x, y) = position(e);
        if self.press.get_value().is_some_and(|p| (p.x - x).abs().max((p.y - y).abs()) > CLICK_MOVES) {
            self.press.set_value(None);
        }
        if is_mouse(e) && e.buttons() == 0 {
            self.point_at_mark(self.mark_at((x, y), MOUSE_REACH));
        }
        if self.fingers.with_value(|f| f.iter().any(|(id, _)| *id == e.pointer_id())) {
            self.move_finger(e.pointer_id(), x);
            return;
        }
        if let Some(from) = self.panning.get_value() {
            self.view.pan((from - x) * self.scale().seconds_per_pixel());
            self.panning.set_value(Some(x));
            self.view.hover.set(None);
            return;
        }
        if let Some((start, _)) = self.drag.get_untracked() {
            self.drag.set(Some((start, x.clamp(0.0, self.scale().plot_width.max(0.0)))));
        }
        self.read_time(self.scale().time_at(x));
    }

    fn point_at_mark(self, mark: Option<FlawMark>) {
        if self.flaw.get_untracked() != mark {
            self.flaw.set(mark);
        }
    }

    /// One finger moves the chart, two zoom it.
    fn move_finger(self, id: i32, x: f64) {
        let before = self.fingers.get_value();
        self.fingers.update_value(|fingers| {
            fingers.iter_mut().filter(|(other, _)| *other == id).for_each(|(_, place)| *place = x);
        });
        let after = self.fingers.get_value();
        let per_pixel = self.scale().seconds_per_pixel();
        match (before.as_slice(), after.as_slice()) {
            ([(_, a0), (_, b0)], [(_, a1), (_, b1)]) => {
                let distance = |a: f64, b: f64| (a - b).abs().max(12.0);
                self.view.hover.set(None);
                self.view.zoom(distance(*a0, *b0) / distance(*a1, *b1), (a1 + b1) / 2.0 / self.scale().plot_width);
                self.view.pan(((a0 + b0) - (a1 + b1)) / 2.0 * per_pixel);
            }
            ([(_, from), ..], _) if *from != x => {
                self.view.hover.set(None);
                self.view.pan((from - x) * per_pixel);
            }
            _ => {}
        }
    }

    pub fn up(self, e: &PointerEvent) {
        self.release(e.pointer_id());
        let press = self.press.get_value().filter(|p| p.pointer == e.pointer_id());
        self.press.set_value(None);
        let reach = if is_mouse(e) { MOUSE_REACH } else { FINGER_REACH };
        if let Some(mark) = press.and_then(|p| self.mark_at((p.x, p.y), reach)) {
            self.open(mark);
        }
    }

    pub fn cancel(self, e: &PointerEvent) {
        self.drag.set(None);
        self.press.set_value(None);
        self.release(e.pointer_id());
    }

    pub fn leave(self) {
        self.flaw.set(None);
        if self.drag.get_untracked().is_none() {
            self.view.hover.set(None);
        }
    }

    fn release(self, id: i32) {
        self.fingers.update_value(|fingers| fingers.retain(|(other, _)| *other != id));
        self.panning.set_value(None);
        let Some((from, to)) = self.drag.get_untracked() else { return };
        self.drag.set(None);
        if (from - to).abs() > SHORTEST_DRAG {
            let time = self.scale();
            let (a, b) = (time.time_at(from.min(to)), time.time_at(from.max(to)));
            match self.view.is_measuring() {
                true => self.view.measured.set(Some((a.round(), b.round()))),
                false => self.view.select(a, b),
            }
        }
    }

    pub fn wheel(self, e: &WheelEvent) {
        let time = self.scale();
        if e.ctrl_key() || e.meta_key() {
            e.prevent_default();
            let factor = (e.delta_y().clamp(-120.0, 120.0) * 0.0022).exp();
            self.view.zoom(factor, f64::from(e.offset_x()) / time.plot_width.max(1.0));
        } else if e.delta_x().abs() > e.delta_y().abs() {
            e.prevent_default();
            self.view.pan(e.delta_x() * time.seconds_per_pixel());
        }
    }

    pub fn key(self, e: &KeyboardEvent) {
        let time = self.scale();
        let step = (time.span() / 60.0).max(time.bucket);
        let from = self.view.hover.get_untracked().unwrap_or(time.t1);
        match (e.key().as_str(), e.shift_key()) {
            ("ArrowLeft", true) => self.view.shift(-0.25),
            ("ArrowRight", true) => self.view.shift(0.25),
            ("ArrowLeft", _) => self.read_time(from - step),
            ("ArrowRight", _) => self.read_time(from + step),
            ("+" | "=", _) => self.zoom_with_key(0.6),
            ("-" | "_", _) => self.zoom_with_key(1.0 / 0.6),
            ("0", _) => self.view.show_live(DEFAULT_SPAN),
            ("Enter", _) if self.view.is_measuring() => self.view.mark(from.round()),
            ("Enter", _) => {
                let place = (time.x(from), bar_line(&time));
                let reach = (step / time.seconds_per_pixel()).max(MOUSE_REACH);
                let Some(mark) = self.mark_at(place, reach) else { return };
                self.open(mark);
            }
            _ => return,
        }
        e.prevent_default();
    }

    fn zoom_with_key(self, factor: f64) {
        self.view.hover.set(None);
        self.view.zoom(factor, 0.5);
    }

    fn mark_at(self, place: (f64, f64), reach: f64) -> Option<FlawMark> {
        if self.is_compact {
            return None;
        }
        let apps = self.lines.with_untracked(|lines| apps_of(lines.iter().copied()));
        self.ctx.peek(|ground| flaw_at(ground, &apps, &self.scale(), place, reach))
    }

    /// Opens a damaged or missing packet. The moment is left in the address of
    /// this page, so that Back returns to it.
    fn open(self, mark: FlawMark) {
        let (path, search) = browser::address();
        let here = super::card::address_with_moment(&path, &search, Some(mark.t));
        if let Ok(history) = window().history() {
            let state = history.state().unwrap_or(JsValue::NULL);
            let _ = history.replace_state_with_url(&state, "", Some(&in_folder(&here)));
        }
        self.navigate.with_value(|go| go(&format!("/packets?id={}", mark.id), NavigateOptions::default()));
    }
}
