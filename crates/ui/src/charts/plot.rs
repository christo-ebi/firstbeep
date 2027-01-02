use firstbeep_core::ground::Ground;
use firstbeep_core::mission::{Health, Subsystem};
use web_sys::CanvasRenderingContext2d;

use super::extras::Trial;
use super::lines::{Curve, height_at};
use super::scale::{Range, TimeScale, value_ticks};
use super::theme::Theme;
use crate::state::extras::Extras;
use crate::state::{ChartLine, Marks};

/// Everything that is needed to draw one frame.
#[derive(Clone, Copy)]
pub struct Plot<'a> {
    pub canvas: &'a CanvasRenderingContext2d,
    pub theme: &'a Theme,
    pub time: TimeScale,
    /// Heights in pixels between which the values are drawn.
    pub top: f64,
    pub bottom: f64,
    /// Height of the lane for events, or 0.
    pub event_lane: f64,
    pub marks: Marks,
    pub extras: Extras,
    pub trial: Option<Trial>,
    pub is_smooth: bool,
    pub has_packet_bars: bool,
    /// Moment to point out.
    pub moment: Option<f64>,
    /// How much of the lines is drawn, from 0 to 1. New ones are drawn in.
    pub reveal: f64,
}

/// The end of a live line, for the dot that moves with it.
#[derive(Clone, Copy)]
pub struct LiveEnd {
    pub x: f64,
    pub y: f64,
    pub health: Health,
}

/// A line with the range it is drawn in.
pub struct ScaledLine {
    pub line: ChartLine,
    pub range: Range,
}

impl Plot<'_> {
    pub fn x(&self, t: f64) -> f64 {
        self.time.x(t)
    }

    pub fn y(&self, range: Range, value: f64) -> f64 {
        self.bottom - (value - range.low) / range.size() * (self.bottom - self.top)
    }

    pub fn em(&self) -> f64 {
        self.theme.em
    }

    // ---- drawing helpers. Canvas calls that can fail only draw nothing.

    pub fn stroke_line(&self, x0: f64, y0: f64, x1: f64, y1: f64) {
        self.canvas.begin_path();
        self.canvas.move_to(x0, y0);
        self.canvas.line_to(x1, y1);
        self.canvas.stroke();
    }

    /// A vertical line that is sharp on the pixel grid.
    pub fn stroke_vertical(&self, x: f64, from: f64, to: f64) {
        let x = x.round() + 0.5;
        self.stroke_line(x, from, x, to);
    }

    pub fn text(&self, text: &str, x: f64, y: f64) {
        let _ = self.canvas.fill_text(text, x, y);
    }

    pub fn text_width(&self, text: &str) -> f64 {
        self.canvas.measure_text(text).map_or(0.0, |m| m.width())
    }

    pub fn blend(&self, mode: &str) {
        let _ = self.canvas.set_global_composite_operation(mode);
    }

    pub fn dash(&self, pattern: &[f64]) {
        let numbers: js_sys::Array = pattern.iter().map(|n| wasm_bindgen::JsValue::from_f64(*n)).collect();
        let _ = self.canvas.set_line_dash(&numbers);
    }

    pub fn circle(&self, x: f64, y: f64, radius: f64) {
        self.canvas.begin_path();
        let _ = self.canvas.arc(x, y, radius, 0.0, std::f64::consts::TAU);
    }

    /// A vertical gradient from one colour to another.
    pub fn fade(&self, from: f64, to: f64, first: &str, last: &str) -> web_sys::CanvasGradient {
        let gradient = self.canvas.create_linear_gradient(0.0, from, 0.0, to);
        let _ = gradient.add_color_stop(0.0, first);
        let _ = gradient.add_color_stop(1.0, last);
        gradient
    }

    /// Outline of a label that is centred on `x` but stays on the chart.
    /// Returns its left edge.
    pub fn label_box(&self, x: f64, y: f64, width: f64, radius: f64) -> f64 {
        let left = (x - width / 2.0).clamp(0.0, (self.time.width - width).max(0.0));
        self.round_rect(left, y - 0.72 * self.em(), width, 1.44 * self.em(), radius);
        left
    }

    pub fn round_rect(&self, x: f64, y: f64, width: f64, height: f64, radius: f64) {
        let c = self.canvas;
        let (right, foot) = (x + width, y + height);
        c.begin_path();
        c.move_to(x + radius, y);
        let _ = c.arc_to(right, y, right, foot, radius);
        let _ = c.arc_to(right, foot, x, foot, radius);
        let _ = c.arc_to(x, foot, x, y, radius);
        let _ = c.arc_to(x, y, right, y, radius);
        c.close_path();
    }

    // ---- the whole chart

    /// Draws everything. Returns the live end of a single line. Lines on one
    /// scale show its numbers; lines with their own scales have none.
    pub fn draw(&self, ground: &Ground, lines: &[ScaledLine], is_shared: bool, hover: Option<f64>) -> Option<LiveEnd> {
        let c = self.canvas;
        c.set_font(&format!("{}px {}", 0.8 * self.em(), self.theme.font));
        c.set_line_join("round");
        c.set_line_cap("round");
        c.set_text_baseline("middle");
        let first = lines.first()?;
        let single = (lines.len() == 1).then_some(first);
        let curves: Vec<Vec<Curve>> = lines.iter().map(|l| self.curves(&ground.history, l)).collect();

        self.draw_lines(lines, &curves);
        self.blend("destination-over");
        if let Some(line) = single {
            self.draw_earlier(ground, line);
        }
        let room = ((self.bottom - self.top) / (2.9 * self.em())).clamp(2.0, 7.0);
        let has_numbers = single.is_some() || is_shared;
        let ticks = if has_numbers { value_ticks(first.line.param, first.range, room) } else { vec![] };
        self.draw_grid(&ticks, first.range);
        self.blend("source-over");
        self.draw_values(&ticks, first, single.is_some());

        let subsystems: Vec<Subsystem> = lines.iter().map(|l| l.line.param.app.subsystem).collect();
        if self.has_packet_bars {
            let apps = super::packet_bars::apps_of(lines.iter().map(|l| l.line));
            self.draw_packet_bars(&ground.history, &apps);
        }
        self.draw_events(ground, &subsystems);
        self.draw_notes(ground, &subsystems);
        self.draw_commands(ground, &subsystems);
        if let Some(line) = single {
            self.draw_extras(ground, line);
        }
        self.draw_moment();
        if let Some(t) = hover.filter(|t| *t >= self.time.t0 && *t <= self.time.t1) {
            self.draw_reading(t, lines, &curves);
        }

        let line = single?;
        let health = line.line.param.health_of(ground.history.latest(line.line.param));
        Some(LiveEnd { x: self.time.plot_width, y: height_at(curves.first()?, self.time.plot_width)?, health })
    }

    fn draw_lines(&self, lines: &[ScaledLine], curves: &[Vec<Curve>]) {
        let c = self.canvas;
        c.save();
        c.begin_path();
        c.rect(0.0, 0.0, self.time.plot_width * self.reveal, self.bottom + 1.0);
        c.clip();
        for (line, curves) in lines.iter().zip(curves) {
            if lines.len() == 1 {
                self.draw_by_limits(line.line.param, line.range, curves);
            } else {
                self.draw_plain(line.line.colour, curves);
            }
        }
        // Older data dissolves into the left edge.
        self.blend("destination-out");
        let width = 3.2 * self.em();
        let gradient = c.create_linear_gradient(0.0, 0.0, width, 0.0);
        let _ = gradient.add_color_stop(0.0, "rgba(0,0,0,.92)");
        let _ = gradient.add_color_stop(1.0, "rgba(0,0,0,0)");
        c.set_fill_style_canvas_gradient(&gradient);
        c.fill_rect(0.0, 0.0, width, self.bottom + 1.0);
        c.restore();
    }

    /// A line at the time being read, with a dot on each curve.
    fn draw_reading(&self, t: f64, lines: &[ScaledLine], curves: &[Vec<Curve>]) {
        let c = self.canvas;
        let x = self.x(t);
        c.set_stroke_style_str(&self.theme.ink3);
        c.set_line_width(1.0);
        self.stroke_vertical(x, 0.0, self.time.height - 1.7 * self.em());
        for (line, curves) in lines.iter().zip(curves) {
            let Some(y) = height_at(curves, x) else { continue };
            let part = (self.bottom - y) / (self.bottom - self.top);
            let value = line.range.low + part * line.range.size();
            let colour = if lines.len() == 1 {
                self.theme.health(line.line.param.health_of(value))
            } else {
                self.theme.line(line.line.colour)
            };
            self.circle(x, y, 4.5);
            c.set_fill_style_str(colour);
            c.fill();
            c.set_stroke_style_str(&self.theme.card);
            c.set_line_width(2.0);
            c.stroke();
        }
    }
}
