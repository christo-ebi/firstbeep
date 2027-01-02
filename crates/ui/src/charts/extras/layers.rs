use firstbeep_core::ground::Ground;
use firstbeep_core::mission::Param;

use super::Trial;
use crate::charts::lines::Curve;
use crate::charts::plot::{Plot, ScaledLine};
use crate::charts::scale::{Range, TimeScale};
use crate::state::extras::Extra;

impl Plot<'_> {
    /// Everything that was switched on for a single line, over the line itself.
    pub fn draw_extras(&self, ground: &Ground, line: &ScaledLine) {
        let param = line.line.param;
        if let Some(trial) = self.trial {
            self.draw_trial(param, line.range, trial);
        }
        if self.extras.has(Extra::Extremes) && param.is_number() {
            self.draw_extremes(ground, param, line.range);
        }
    }

    /// The same value from an earlier time. It is drawn as if it were now.
    pub fn draw_earlier(&self, ground: &Ground, line: &ScaledLine) {
        let Some(shift) = self.extras.shift() else { return };
        let time = TimeScale { t0: self.time.t0 - shift, t1: self.time.t1 - shift, ..self.time };
        let earlier = Plot { time, ..*self };
        let curves: Vec<Curve> = earlier.curves(&ground.history, line);
        let c = self.canvas;
        c.save();
        c.begin_path();
        c.rect(0.0, 0.0, self.time.plot_width, self.bottom + 1.0);
        c.clip();
        c.set_global_alpha(0.75);
        self.stroke_curves(&self.theme.ink3, &curves);
        c.restore();
    }

    fn draw_extremes(&self, ground: &Ground, param: Param, range: Range) {
        let from = self.time.t0.max(ground.history.first_t()).ceil();
        let values = ground.history.between(param, from, self.time.t1);
        let known = || values.iter().enumerate().filter(|(_, v)| !v.is_nan()).map(|(i, v)| (i, f64::from(*v)));
        let low = known().min_by(|a, b| a.1.total_cmp(&b.1));
        let high = known().max_by(|a, b| a.1.total_cmp(&b.1));
        let (Some(low), Some(high)) = (low, high) else { return };
        // Where nothing moves, there is no lowest value to point out.
        if low.1 == high.1 {
            return;
        }
        for ((at, value), name, above) in [(low, "Low", false), (high, "High", true)] {
            self.draw_extreme(from + at as f64, value, &format!("{name} {}", param.text(value)), range, above, param);
        }
    }

    fn draw_extreme(&self, t: f64, value: f64, text: &str, range: Range, above: bool, param: Param) {
        let (c, em) = (self.canvas, self.em());
        let (x, y) = (self.x(t), self.y(range, value));
        self.circle(x, y, 4.0);
        c.set_fill_style_str(self.theme.health(param.health_of(value)));
        c.fill();
        c.set_stroke_style_str(&self.theme.card);
        c.set_line_width(2.0);
        c.stroke();
        let middle = if above { (y - 1.3 * em).max(0.9 * em) } else { (y + 1.3 * em).min(self.bottom - 0.6 * em) };
        let left = self.label_box(x, middle, self.text_width(text) + em, 0.72 * em);
        c.set_fill_style_str(&self.theme.raise);
        c.fill();
        c.set_fill_style_str(&self.theme.ink);
        self.text(text, left + 0.5 * em, middle + 0.5);
    }

    fn draw_trial(&self, param: Param, range: Range, trial: Trial) {
        let (c, em) = (self.canvas, self.em());
        let y = self.y(range, trial.limit).round() + 0.5;
        let colour = self.theme.health(firstbeep_core::mission::Health::Warning);
        c.set_stroke_style_str(colour);
        c.set_line_width(2.0);
        self.stroke_line(0.0, y, self.time.width, y);
        let text = format!("Trying {}", param.text(trial.limit));
        let left = self.label_box(self.time.width, y, self.text_width(&text) + em, 0.72 * em);
        c.set_fill_style_str(&self.theme.card);
        c.fill();
        c.set_line_width(1.0);
        c.stroke();
        c.set_fill_style_str(&self.theme.ink);
        self.text(&text, left + 0.5 * em, y + 0.5);
    }
}
