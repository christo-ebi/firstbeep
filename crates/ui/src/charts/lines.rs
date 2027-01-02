use firstbeep_core::ground::History;
use firstbeep_core::mission::{Health, Param};
use web_sys::CanvasGradient;

use super::plot::{Plot, ScaledLine};
use super::scale::Range;
use super::smooth::{Pt, curve_at, runs, slopes, widen};

/// An unbroken piece of a line.
pub struct Curve {
    /// Corners in pixels.
    points: Vec<(f64, f64)>,
    /// Steepness at each corner. Empty for straight lines.
    slopes: Vec<f64>,
    /// The averages it is made of, with their true lows and highs.
    buckets: Vec<Pt>,
}

/// Height of a line at `x`.
pub fn height_at(curves: &[Curve], x: f64) -> Option<f64> {
    curves.iter().find_map(|curve| {
        if !curve.slopes.is_empty() {
            return curve_at(&curve.points, &curve.slopes, x);
        }
        let mut pieces = curve.points.iter().zip(curve.points.iter().skip(1));
        let (a, b) = pieces.find(|(a, b)| x >= a.0 && x <= b.0)?;
        let part = if b.0 > a.0 { (x - a.0) / (b.0 - a.0) } else { 1.0 };
        Some(a.1 + (b.1 - a.1) * part)
    })
}

impl Plot<'_> {
    /// The visible part of one line.
    pub fn curves(&self, history: &History, line: &ScaledLine) -> Vec<Curve> {
        let param = line.line.param;
        let size = if param.is_number() { self.time.bucket } else { 1.0 };
        // Begins before the visible part, so that the line enters from outside.
        let from = (((self.time.t0 - 2.0 * size) / size).floor() * size).max(history.first_t());
        let mut to = self.time.t1 + size + 1.0;
        if to < history.last_t() {
            // The newest sample ends the line only when it is in view.
            to = (to / size).floor() * size - 1.0;
        }
        let pieces = runs(history.between(param, from, to), from, size, history.usual_pause(param) as usize);
        let whole = |point| widen(point, size, |from, to| history.range(param, from, to));
        let wide = |buckets: Vec<Pt>| buckets.into_iter().map(whole).collect();
        pieces.into_iter().map(|buckets| self.curve(param, line.range, wide(buckets))).collect()
    }

    fn curve(&self, param: Param, range: Range, buckets: Vec<Pt>) -> Curve {
        let mut points: Vec<(f64, f64)> = Vec::with_capacity(buckets.len());
        for bucket in &buckets {
            let (x, y) = (self.x(bucket.t), self.y(range, bucket.mean));
            // States change in steps.
            if let Some((_, last)) = points.last().copied().filter(|(_, last)| !param.is_number() && *last != y) {
                points.push((x, last));
            }
            points.push((x, y));
        }
        let is_smooth = self.is_smooth && param.is_number();
        let slopes = if is_smooth { slopes(&points) } else { vec![] };
        Curve { points, slopes, buckets }
    }

    /// Adds a curve to the current path.
    fn trace(&self, curve: &Curve) {
        let c = self.canvas;
        let mut points = curve.points.iter().copied();
        let Some(mut a) = points.next() else { return };
        c.move_to(a.0, a.1);
        let mut slopes = curve.slopes.iter().copied();
        let mut slope = slopes.next();
        for b in points {
            let next = slopes.next();
            if let (Some(m0), Some(m1)) = (slope, next) {
                let third = (b.0 - a.0) / 3.0;
                c.bezier_curve_to(a.0 + third, a.1 + m0 * third, b.0 - third, b.1 - m1 * third, b.0, b.1);
            } else {
                c.line_to(b.0, b.1);
            }
            (a, slope) = (b, next);
        }
    }

    /// One of several lines, in its own colour.
    pub fn draw_plain(&self, colour: u8, curves: &[Curve]) {
        self.stroke_curves(self.theme.line(colour), curves);
    }

    pub fn stroke_curves(&self, colour: &str, curves: &[Curve]) {
        self.canvas.set_stroke_style_str(colour);
        self.canvas.set_line_width(2.0);
        for curve in curves {
            self.canvas.begin_path();
            self.trace(curve);
            self.canvas.stroke();
        }
    }

    /// Vertical gradient that changes colour exactly at the limits. `opacity`
    /// is asked with the height, from 0 at the top to 1 at the bottom.
    fn limit_gradient(
        &self,
        param: Param,
        range: Range,
        health: impl Fn(f64) -> Health,
        opacity: impl Fn(f64) -> f64,
    ) -> CanvasGradient {
        let gradient = self.canvas.create_linear_gradient(0.0, self.top, 0.0, self.bottom);
        let inside = param.limits.into_iter().rev().filter(|limit| range.contains(*limit));
        let cuts: Vec<f64> = std::iter::once(range.high).chain(inside).chain(std::iter::once(range.low)).collect();
        for (above, below) in cuts.iter().zip(cuts.iter().skip(1)) {
            let colour = self.theme.health(health((above + below) / 2.0));
            for value in [above, below] {
                let at = ((range.high - value) / range.size()).clamp(0.0, 1.0);
                let alpha = (opacity(at).clamp(0.0, 1.0) * 255.0) as u8;
                let _ = gradient.add_color_stop(at as f32, &format!("{colour}{alpha:02x}"));
            }
        }
        gradient
    }

    /// A single line, coloured by its limits, with a fading fill below it.
    pub fn draw_by_limits(&self, param: Param, range: Range, curves: &[Curve]) {
        let c = self.canvas;
        let heights = curves.iter().flat_map(|curve| &curve.points).map(|(_, y)| *y);
        let highest = heights.fold(self.bottom, f64::min);
        let peak = ((highest - self.top) / (self.bottom - self.top)).clamp(0.0, 0.95);
        // The area under the curve reaches below low limits even when the value
        // is fine, so low states are not coloured here but as dips below.
        let [low_alarm, low_warning, ..] = param.limits;
        let low = if low_warning.is_nan() { low_alarm } else { low_warning };
        let health = |v: f64| param.health_of(v);
        let above_low = |v: f64| if v < low { Health::Nominal } else { health(v) };
        let fading = |at: f64| 0.30 * (1.0 - (at - peak) / (1.0 - peak)).clamp(0.0, 1.0).powf(1.2);
        let fill = self.limit_gradient(param, range, above_low, fading);
        let band = self.limit_gradient(param, range, health, |_| 0.20);
        let dip = self.limit_gradient(param, range, health, |_| 0.30);
        let stroke = self.limit_gradient(param, range, health, |_| 1.0);
        for curve in curves {
            self.fill_to(curve, self.bottom, &fill);
            if low > range.low && curve.buckets.iter().any(|b| b.lo < low) {
                self.fill_dip(curve, self.y(range, low), &dip);
            }
            if self.time.bucket > 1.0 && param.is_number() && curve.buckets.len() > 1 {
                self.fill_band(curve, range, &band);
            }
            c.begin_path();
            self.trace(curve);
            c.set_stroke_style_canvas_gradient(&stroke);
            c.set_line_width(2.0);
            c.stroke();
            self.dot_hidden_peaks(param, range, curve);
        }
    }

    /// Fills the area between a curve and a height.
    fn fill_to(&self, curve: &Curve, y: f64, colour: &CanvasGradient) {
        let c = self.canvas;
        let (Some(first), Some(last)) = (curve.points.first(), curve.points.last()) else { return };
        c.begin_path();
        self.trace(curve);
        c.line_to(last.0, y);
        c.line_to(first.0, y);
        c.close_path();
        c.set_fill_style_canvas_gradient(colour);
        c.fill();
    }

    /// The area between the low limit and a curve that is below it.
    fn fill_dip(&self, curve: &Curve, limit: f64, colour: &CanvasGradient) {
        let c = self.canvas;
        c.save();
        c.begin_path();
        c.rect(0.0, limit, self.time.width, (self.bottom - limit).max(0.0));
        c.clip();
        self.fill_to(curve, limit, colour);
        c.restore();
    }

    /// True lows and highs behind the average.
    fn fill_band(&self, curve: &Curve, range: Range, colour: &CanvasGradient) {
        let c = self.canvas;
        c.begin_path();
        // The first point of a path starts it, also with `line_to`.
        curve.buckets.iter().for_each(|b| c.line_to(self.x(b.t), self.y(range, b.hi)));
        curve.buckets.iter().rev().for_each(|b| c.line_to(self.x(b.t), self.y(range, b.lo)));
        c.close_path();
        c.set_fill_style_canvas_gradient(colour);
        c.fill();
    }

    /// Dots for samples past a limit that the average does not show.
    fn dot_hidden_peaks(&self, param: Param, range: Range, curve: &Curve) {
        for (i, bucket) in curve.buckets.iter().enumerate() {
            // Next to a visible crossing the line already tells the story.
            let around = curve.buckets.iter().skip(i.saturating_sub(1)).take(if i == 0 { 2 } else { 3 });
            let drawn = around.map(|b| param.health_of(b.mean)).max().unwrap_or(Health::Nominal);
            for value in [bucket.lo, bucket.hi] {
                let health = param.health_of(value);
                if health > drawn {
                    self.circle(self.x(bucket.t), self.y(range, value), 2.5);
                    self.canvas.set_fill_style_str(self.theme.health(health));
                    self.canvas.fill();
                }
            }
        }
    }
}
