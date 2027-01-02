use leptos::prelude::*;

use super::extras::{Tool, Trial};
use super::live_edge;
use super::window::{DEFAULT_SPAN, Win};
use crate::state::Ctx;

/// Seconds shown either side of a linked moment.
const AROUND: f64 = 300.0;

/// What a chart shows and how. Charts that are stacked share one, so they move
/// together.
#[derive(Clone, Copy)]
pub struct ChartView {
    ctx: Ctx,
    pub window: RwSignal<Win>,
    /// Time that is being read.
    pub hover: RwSignal<Option<f64>>,
    /// Smooth curves, or straight lines through every sample.
    pub is_smooth: RwSignal<bool>,
    /// Moment to point out, from a link.
    pub moment: RwSignal<Option<f64>>,
    pub tool: RwSignal<Tool>,
    /// Two moments, while something is measured.
    pub measured: RwSignal<Option<(f64, f64)>>,
    pub trial: RwSignal<Option<Trial>>,
    /// Part of the width that the time axis takes, from 0 to 1.
    pub plot_share: RwSignal<f64>,
}

impl ChartView {
    pub fn new(ctx: Ctx) -> ChartView {
        let view = ChartView {
            ctx,
            window: RwSignal::new(Win::live(DEFAULT_SPAN)),
            hover: RwSignal::new(None),
            is_smooth: RwSignal::new(true),
            moment: RwSignal::new(None),
            tool: RwSignal::new(Tool::None),
            measured: RwSignal::new(None),
            trial: RwSignal::new(None),
            plot_share: RwSignal::new(1.0),
        };
        // Going live again clears the moment.
        Effect::new(move |_| {
            if view.is_live() {
                view.moment.set(None);
            }
        });
        view
    }

    /// Takes another tool. What the one before had marked is gone.
    pub fn use_tool(self, tool: Tool) {
        self.tool.set(tool);
        self.measured.set(None);
        self.trial.set(None);
    }

    pub fn is_measuring(self) -> bool {
        self.tool.get_untracked() == Tool::Measure
    }

    /// Sets the first mark, or the second if the first is there alone.
    pub fn mark(self, t: f64) {
        self.measured.update(|own| {
            *own = Some(match *own {
                Some((a, b)) if a == b && a != t => (a.min(t), a.max(t)),
                _ => (t, t),
            });
        });
    }

    /// Moves the same span around another moment.
    pub fn center(self, t: f64) {
        let (now, start) = self.limits();
        self.window.update(|w| {
            let end = t + w.span / 2.0;
            *w = if end >= now { Win::live(w.span) } else { Win::select(end - w.span, end, now, start) };
        });
    }

    /// Latest and earliest time there is.
    fn limits(self) -> (f64, f64) {
        (live_edge(), self.ctx.peek(|ground| ground.history.first_t()))
    }

    pub fn is_live(self) -> bool {
        self.window.with(|w| w.end.is_none())
    }

    pub fn show_live(self, span: f64) {
        self.window.set(Win::live(span));
    }

    pub fn toggle_live(self) {
        self.window.update(|w| w.end = if w.end.is_none() { Some(live_edge()) } else { None });
    }

    /// Freezes the chart around a moment and marks it.
    pub fn jump_to(self, t: f64) {
        let t = t.floor();
        let (now, start) = self.limits();
        // Keeps the zoom if it is close enough to be useful.
        let half = self.window.with_untracked(|w| if w.end.is_some() { w.span / 2.0 } else { AROUND }).min(AROUND);
        self.window.set(Win::select(t - half, t + half, now, start));
        self.moment.set(Some(t));
        self.hover.set(None);
    }

    /// Shows the time between two moments.
    pub fn select(self, a: f64, b: f64) {
        let (now, start) = self.limits();
        self.window.set(Win::select(a, b, now, start));
    }

    /// Zooms around a point, from 0 at the left edge to 1 at the right.
    pub fn zoom(self, factor: f64, at: f64) {
        let (now, start) = self.limits();
        self.window.update(|w| *w = w.zoom(factor, at.clamp(0.0, 1.0), now, start));
    }

    /// Zooms around the middle, or keeps the present in view when live.
    pub fn zoom_step(self, factor: f64) {
        let is_live = self.window.with_untracked(|w| w.end.is_none());
        self.zoom(factor, if is_live { 1.0 } else { 0.5 });
    }

    pub fn pan(self, seconds: f64) {
        let (now, start) = self.limits();
        self.window.update(|w| *w = w.pan(seconds, now, start));
    }

    /// Moves by a part of what is visible.
    pub fn shift(self, part: f64) {
        self.pan(self.window.with_untracked(|w| w.span) * part);
    }
}
