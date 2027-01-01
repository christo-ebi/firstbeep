use firstbeep_core::format;
use firstbeep_core::mission::Param;

use super::plot::{Plot, ScaledLine};
use super::scale::{Range, time_step};

const LIMIT_NAMES: [&str; 4] = ["Low alarm", "Low warning", "High warning", "High alarm"];

impl Plot<'_> {
    /// Grid lines and time labels, drawn behind the data.
    pub fn draw_grid(&self, ticks: &[(f64, String)], range: Range) {
        let (c, em) = (self.canvas, self.em());
        c.set_line_width(1.0);
        c.set_stroke_style_str(&self.theme.grid);
        for (value, _) in ticks {
            let y = self.y(range, *value).round() + 0.5;
            self.stroke_line(0.0, y, self.time.width, y);
        }
        let most = (self.time.plot_width / (8.0 * em)).max(2.0);
        let step = time_step(self.time.span(), most);
        let mut t = (self.time.t0 / step).ceil() * step;
        while t <= self.time.t1 {
            let x = self.x(t).round() + 0.5;
            c.set_stroke_style_str(&self.theme.grid);
            self.stroke_line(x, 0.0, x, self.time.height);
            let label = if step < 60.0 { format::clock(t) } else { format::hhmm(t) };
            // Labels fade out towards the right edge instead of being cut.
            let room = (self.time.width - x - self.text_width(&label)) / (2.0 * em);
            c.set_global_alpha(room.clamp(0.0, 1.0));
            c.set_fill_style_str(&self.theme.ink3);
            self.text(&label, x + 0.45 * em, self.time.height - 0.95 * em);
            c.set_global_alpha(1.0);
            t += step;
        }
    }

    /// Numbers beside the grid lines, and the limits of a single line.
    pub fn draw_values(&self, ticks: &[(f64, String)], line: &ScaledLine, with_limits: bool) {
        let em = self.em();
        let (param, range) = (line.line.param, line.range);
        let limits: Vec<(&str, f64)> = LIMIT_NAMES
            .into_iter()
            .zip(param.limits)
            .filter(|(_, limit)| with_limits && range.contains(*limit))
            .collect();
        self.canvas.set_fill_style_str(&self.theme.ink3);
        for (value, label) in ticks {
            let y = self.y(range, *value) - 0.65 * em;
            let is_covered = limits.iter().any(|(_, l)| (self.y(range, *l) - y).abs() < 0.55 * em);
            if y > self.top - 1.6 * em && !is_covered {
                self.text(label, 1.1 * em, y);
            }
        }
        let mut placed = vec![];
        for (name, limit) in limits {
            self.draw_limit(param, name, limit, range, &mut placed);
        }
    }

    /// `placed` holds the height and left edge of labels already drawn. One that
    /// would cover another moves to its left.
    fn draw_limit(&self, param: Param, name: &str, limit: f64, range: Range, placed: &mut Vec<(f64, f64)>) {
        let (c, em) = (self.canvas, self.em());
        let y = self.y(range, limit).round() + 0.5;
        c.set_stroke_style_str(&self.theme.ink3);
        c.set_line_width(1.0);
        self.dash(&[5.0, 4.0]);
        self.stroke_line(0.0, y, self.time.width, y);
        self.dash(&[]);
        let text = format!("{name}: {}", param.text(limit));
        let width = self.text_width(&text) + 1.1 * em;
        // The label is below the line, or above it near the foot.
        let middle = if y + 2.2 * em > self.bottom { y - 1.2 * em } else { y + 1.2 * em };
        let mut x = self.time.width - width - 0.9 * em;
        for (_, left) in placed.iter().filter(|(other, _)| (other - middle).abs() < 1.7 * em) {
            x = x.min(left - width - 0.35 * em);
        }
        placed.push((middle, x));
        self.round_rect(x, middle - 0.78 * em, width, 1.56 * em, 0.78 * em);
        c.set_fill_style_str(&format!("{}e0", self.theme.card));
        c.fill();
        c.set_stroke_style_str(&self.theme.grid);
        c.stroke();
        c.set_fill_style_str(&self.theme.ink2);
        self.text(&text, x + 0.55 * em, middle + 0.5);
    }
}
