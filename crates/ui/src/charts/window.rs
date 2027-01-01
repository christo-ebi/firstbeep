//! The visible time window of a chart, and the zoom and pan arithmetic.

pub const MIN_SPAN: f64 = 10.0;
pub const DEFAULT_SPAN: f64 = 900.0;

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Win {
    /// Seconds shown.
    pub span: f64,
    /// Right edge. `None` follows live data.
    pub end: Option<f64>,
}

impl Win {
    pub fn live(span: f64) -> Win {
        Win { span, end: None }
    }

    pub fn edges(self, now: f64) -> (f64, f64) {
        let t1 = self.end.unwrap_or(now);
        (t1 - self.span, t1)
    }

    /// Longest span the history allows, and the end clamped to it.
    fn fit(span: f64, end: f64, now: f64, start: f64) -> (f64, f64) {
        let span = span.clamp(MIN_SPAN, (now - start).max(MIN_SPAN));
        (span, end.max(start + span).min(now))
    }

    /// Zoom around a point: `at` is 0 at the left edge and 1 at the right.
    /// `factor` below 1 zooms in. A live chart stays live while its right edge
    /// stays at the present.
    pub fn zoom(self, factor: f64, at: f64, now: f64, start: f64) -> Win {
        let (t0, t1) = self.edges(now);
        let anchor = t0 + (t1 - t0) * at;
        let want = (self.span * factor).clamp(MIN_SPAN, (now - start).max(MIN_SPAN));
        let (span, end) = Win::fit(want, anchor + want * (1.0 - at), now, start);
        let at_present = now - end < span * 0.02;
        Win { span, end: if self.end.is_none() && at_present { None } else { Some(end) } }
    }

    /// Move by `dt` seconds. Moving up to the present goes live.
    pub fn pan(self, dt: f64, now: f64, start: f64) -> Win {
        let (_, t1) = self.edges(now);
        let (span, end) = Win::fit(self.span, t1 + dt, now, start);
        Win { span, end: if t1 + dt >= now { None } else { Some(end) } }
    }

    /// Show exactly the dragged range, widened if it is too short.
    pub fn select(a: f64, b: f64, now: f64, start: f64) -> Win {
        let (a, b) = (a.min(b), a.max(b));
        let span = (b - a).max(MIN_SPAN);
        let (span, end) = Win::fit(span, (a + b) / 2.0 + span / 2.0, now, start);
        Win { span, end: Some(end) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const NOW: f64 = 10_000.0;
    const START: f64 = 6_400.0;

    #[test]
    fn zoom_keeps_the_point_under_the_cursor() {
        let w = Win { span: 900.0, end: Some(9000.0) };
        for at in [0.1, 0.5, 0.9] {
            let before = w.edges(NOW).0 + 900.0 * at;
            let z = w.zoom(0.5, at, NOW, START);
            let after = z.edges(NOW).0 + z.span * at;
            assert_eq!(z.span, 450.0);
            assert!((before - after).abs() < 1e-6);
        }
    }

    #[test]
    fn live_stays_live_only_at_the_right_edge() {
        let w = Win::live(900.0);
        assert_eq!(w.zoom(0.5, 1.0, NOW, START), Win::live(450.0));
        assert!(w.zoom(0.5, 0.2, NOW, START).end.is_some());
        // Pausing must survive a zoom.
        let paused = Win { span: 900.0, end: Some(NOW) };
        assert!(paused.zoom(0.5, 1.0, NOW, START).end.is_some());
    }

    #[test]
    fn never_leaves_the_history() {
        let mut w = Win::live(900.0);
        for _ in 0..40 {
            w = w.zoom(1.5, 0.3, NOW, START);
        }
        assert_eq!(w.span, NOW - START);
        for _ in 0..40 {
            w = w.zoom(0.5, 0.0, NOW, START);
        }
        assert_eq!(w.span, MIN_SPAN);
        assert!(w.edges(NOW).0 >= START);
        assert_eq!(Win::live(900.0).pan(-1e9, NOW, START).edges(NOW).0, START);
        assert_eq!(Win { span: 60.0, end: Some(9_000.0) }.pan(1e9, NOW, START), Win::live(60.0));
    }

    #[test]
    fn selection_works_in_both_directions() {
        let a = Win::select(8000.0, 8100.0, NOW, START);
        assert_eq!(a, Win::select(8100.0, 8000.0, NOW, START));
        assert_eq!(a.edges(NOW), (8000.0, 8100.0));
        assert_eq!(Win::select(8000.0, 8001.0, NOW, START).span, MIN_SPAN);
    }
}
