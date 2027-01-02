//! Decides when a chart has to be drawn again, and lets it move smoothly.

use std::cell::Cell;

use firstbeep_core::ground::Ground;
use firstbeep_core::mission::Param;
use leptos::prelude::*;
use wasm_bindgen::JsCast;
use web_sys::{CanvasRenderingContext2d, HtmlCanvasElement};

use super::extras::Trial;
use super::live_edge;
use super::plot::{LiveEnd, Plot, ScaledLine};
use super::scale::{Fit, Range, TimeScale, has_own_scales, value_range};
use super::smooth::bucket_size;
use super::theme::Theme;
use super::view::ChartView;
use super::window::Win;
use crate::browser;
use crate::state::extras::{Extra, Extras};
use crate::state::{ChartLine, Ctx, Marks};

/// Milliseconds in which a movement is mostly over.
const EASE: f64 = 75.0;
/// Milliseconds in which new lines are drawn from left to right.
const REVEAL: f64 = 700.0;
/// Pixels between two points of a smooth line.
const POINT_DISTANCE: f64 = 7.0;

/// Everything that a frame depends on. If it is the same as before, and nothing
/// is moving, the picture is still right.
#[derive(Clone, PartialEq)]
struct Contents {
    lines: Vec<ChartLine>,
    window: Win,
    /// Right edge in half pixels.
    edge: i64,
    size: (i32, i32),
    pixel_ratio: f64,
    look: (bool, u32, u32),
    hover: Option<f64>,
    moment: Option<f64>,
    is_smooth: bool,
    marks: Marks,
    extras: Extras,
    trial: Option<Trial>,
    /// Changes with every command, event and note. New values need no entry of
    /// their own: the right edge moves on with them.
    activity: u64,
}

thread_local! {
    static CHARTS: Cell<u32> = const { Cell::new(0) };
}

/// Shifts the moments at which a live chart is drawn again, from 0 to 1. Charts
/// that are shown together then take turns instead of sharing one long frame.
fn next_phase() -> f64 {
    let number = CHARTS.get();
    CHARTS.set(number.wrapping_add(1));
    f64::from(number % 4) / 4.0
}

/// What a frame has worked out, for the parts around the canvas.
pub struct Drawn {
    pub time: TimeScale,
    pub live_end: Option<LiveEnd>,
}

pub struct Animation {
    phase: f64,
    is_compact: bool,
    is_calm: bool,
    contents: Option<Contents>,
    is_moving: bool,
    drawn_at: f64,
    lines_since: f64,
    span: f64,
    end: f64,
    ranges: Vec<(Param, Range)>,
    theme: Theme,
}

impl Animation {
    pub fn new(is_compact: bool) -> Self {
        Animation {
            phase: next_phase(),
            is_compact,
            is_calm: browser::prefers_calm(),
            contents: None,
            is_moving: true,
            drawn_at: 0.0,
            lines_since: 0.0,
            span: 0.0,
            end: 0.0,
            ranges: vec![],
            theme: Theme::default(),
        }
    }

    /// Draws a frame, unless nothing has changed.
    pub fn frame(
        &mut self,
        ctx: Ctx,
        view: ChartView,
        canvas: &HtmlCanvasElement,
        lines: Vec<ChartLine>,
    ) -> Option<Drawn> {
        let size = (canvas.client_width(), canvas.client_height());
        if size.0 <= 0 || lines.is_empty() {
            return None;
        }
        let window = view.window.get_untracked();
        let mut edge = window.end.unwrap_or_else(live_edge);
        if self.is_calm && window.end.is_none() {
            edge = edge.floor();
        }
        let contents = Contents {
            lines,
            window,
            edge: (edge * f64::from(size.0) / window.span * 2.0 + self.phase) as i64,
            size,
            pixel_ratio: leptos::prelude::window().device_pixel_ratio().max(1.0),
            look: untrack(|| ctx.settings.look()),
            hover: view.hover.get_untracked(),
            moment: view.moment.get_untracked(),
            is_smooth: view.is_smooth.get_untracked(),
            marks: ctx.settings.marks.get_untracked(),
            extras: ctx.settings.extras.get_untracked(),
            trial: view.trial.get_untracked(),
            activity: ctx.peek(|ground| ground.revisions.activity),
        };
        if !self.is_moving && self.contents.as_ref() == Some(&contents) {
            return None;
        }
        let before = self.contents.replace(contents.clone());
        if before.as_ref().is_none_or(|b| b.look != contents.look || b.size != contents.size) {
            self.theme = Theme::read(canvas);
        }
        let context = prepare(canvas, &contents)?;
        ctx.peek(|ground| self.draw(ground, &contents, edge, &context, before.map(|b| b.lines)))
    }

    fn draw(
        &mut self,
        ground: &Ground,
        now: &Contents,
        edge: f64,
        canvas: &CanvasRenderingContext2d,
        lines_before: Option<Vec<ChartLine>>,
    ) -> Option<Drawn> {
        let clock = js_sys::Date::now();
        if lines_before.as_ref() != Some(&now.lines) {
            self.lines_since = clock;
        }
        // Part of the way to go in this frame.
        let is_first = self.drawn_at == 0.0;
        let elapsed = (clock - self.drawn_at).clamp(1.0, 100.0);
        let part = if self.is_calm || is_first { 1.0 } else { 1.0 - (-elapsed / EASE).exp() };
        self.drawn_at = clock;

        let time_moves = self.ease_time(now.window, edge, part);
        let time = self.time_scale(now);
        let is_shared = !has_own_scales(&now.lines);
        let wanted = wanted_ranges(ground, now, edge, is_shared);
        let ranges_move = self.ease_ranges(&now.lines, wanted, part);
        let reveal = if self.is_calm { 1.0 } else { ((clock - self.lines_since) / REVEAL).min(1.0) };
        self.is_moving = time_moves || ranges_move || reveal < 1.0;

        let lines: Vec<ScaledLine> = now
            .lines
            .iter()
            .zip(&self.ranges)
            .map(|(line, (_, range))| ScaledLine { line: *line, range: *range })
            .collect();
        let plot = self.plot(now, canvas, time, reveal);
        let live_end = plot.draw(ground, &lines, is_shared, now.hover);
        let shows_end = now.window.end.is_none() && reveal >= 1.0;
        Some(Drawn { time, live_end: live_end.filter(|_| shows_end) })
    }

    /// Moves the visible time, so that zooming and changing the range glide.
    /// Returns whether it is still moving.
    fn ease_time(&mut self, target: Win, edge: f64, part: f64) -> bool {
        let small = target.span * 0.002;
        self.span += (target.span - self.span) * part;
        self.end += (edge - self.end) * part;
        let is_live = target.end.is_none();
        let has_arrived = (self.span - target.span).abs() < small && (is_live || (self.end - edge).abs() < small);
        if has_arrived {
            self.span = target.span;
            if !is_live {
                self.end = edge;
            }
        }
        !has_arrived
    }

    fn time_scale(&self, now: &Contents) -> TimeScale {
        let (width, height) = (f64::from(now.size.0), f64::from(now.size.1));
        let em = self.theme.em;
        let plot_width = width - 0.75 * em;
        let bucket = if now.is_smooth { bucket_size(self.span, plot_width, POINT_DISTANCE) } else { 1.0 };
        TimeScale { t0: self.end - self.span, t1: self.end, plot_width, width, height, bucket, em }
    }

    /// Returns whether any range is still moving.
    fn ease_ranges(&mut self, lines: &[ChartLine], wanted: Vec<Range>, part: f64) -> bool {
        let before = std::mem::take(&mut self.ranges);
        let mut is_moving = false;
        for (line, to) in lines.iter().zip(wanted) {
            let from = before.iter().find(|(param, _)| *param == line.param).map(|(_, range)| *range);
            let range = match from {
                Some(from) if !from.is_close_to(to) => {
                    is_moving = true;
                    from.towards(to, part)
                }
                _ => to,
            };
            self.ranges.push((line.param, range));
        }
        is_moving
    }

    fn plot<'a>(
        &'a self,
        now: &Contents,
        canvas: &'a CanvasRenderingContext2d,
        time: TimeScale,
        reveal: f64,
    ) -> Plot<'a> {
        let em = self.theme.em;
        // Events have a lane of their own below the command labels.
        let event_lane = if now.marks.shows_events() { 1.35 * em } else { 0.0 };
        let head = if self.is_compact { 2.0 * em } else { self.theme.inset + 2.1 * em };
        Plot {
            canvas,
            theme: &self.theme,
            time,
            top: event_lane + head,
            bottom: time.height - if self.is_compact { 1.9 * em } else { 3.95 * em },
            event_lane,
            marks: now.marks,
            extras: now.extras,
            trial: now.trial,
            is_smooth: now.is_smooth,
            has_packet_bars: !self.is_compact,
            moment: now.moment,
            reveal: 1.0 - (1.0 - reveal).powi(3),
        }
    }
}

fn wanted_ranges(ground: &Ground, now: &Contents, edge: f64, is_shared: bool) -> Vec<Range> {
    let fit = match (now.extras.has(Extra::Fit), now.lines.len()) {
        (true, _) => Fit::Line,
        (false, 1) => Fit::WithLimits,
        (false, _) => Fit::Plain,
    };
    let range = |line: &ChartLine| {
        let of =
            |shift: f64| value_range(&ground.history, line.param, (edge - now.window.span - shift, edge - shift), fit);
        let earlier = now.extras.shift().filter(|shift| now.lines.len() == 1 && has_values(ground, now, edge - shift));
        let own = earlier.map_or(of(0.0), |shift| of(0.0).joined(of(shift)));
        // A limit that is being tried is always in sight.
        now.trial.map_or(own, |trial| own.joined(Range { low: trial.limit, high: trial.limit }))
    };
    let ranges: Vec<Range> = now.lines.iter().map(range).collect();
    match ranges.iter().copied().reduce(Range::joined).filter(|_| is_shared) {
        Some(all) => vec![all; ranges.len()],
        None => ranges,
    }
}

/// Whether the single line has anything in a time that ends at `edge`.
fn has_values(ground: &Ground, now: &Contents, edge: f64) -> bool {
    let values = |line: &ChartLine| ground.history.between(line.param, edge - now.window.span, edge);
    edge > ground.history.first_t() && now.lines.first().is_some_and(|line| values(line).iter().any(|v| !v.is_nan()))
}

/// Clears the canvas and makes it as sharp as the screen.
fn prepare(canvas: &HtmlCanvasElement, now: &Contents) -> Option<CanvasRenderingContext2d> {
    let pixels = |length: i32| (f64::from(length) * now.pixel_ratio).round() as u32;
    let (width, height) = (pixels(now.size.0), pixels(now.size.1));
    if canvas.width() != width || canvas.height() != height {
        canvas.set_width(width);
        canvas.set_height(height);
    }
    let context = canvas.get_context("2d").ok()??.dyn_into::<CanvasRenderingContext2d>().ok()?;
    let _ = context.set_transform(now.pixel_ratio, 0.0, 0.0, now.pixel_ratio, 0.0, 0.0);
    context.clear_rect(0.0, 0.0, f64::from(now.size.0), f64::from(now.size.1));
    Some(context)
}
