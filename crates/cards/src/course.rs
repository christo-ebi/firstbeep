//! Values over time, in as many pieces as there is room for. Nothing is hidden: each
//! piece keeps its true lowest and highest value.

use std::fmt::Write;

use firstbeep_core::ground::History;
use firstbeep_core::mission::{Param, Size};

use crate::drawing::{Drawing, Range, Style, Tone};
use crate::numbers::mean;

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Piece {
    /// Middle of the piece, from 0 at the beginning to 1 now.
    pub at: f64,
    pub low: f64,
    pub high: f64,
    pub mean: f64,
}

/// A stretch of time up to now.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Window {
    pub from: f64,
    pub to: f64,
}

impl Window {
    /// The last minutes. The second that is being filled is left out.
    pub fn last(history: &History, minutes: u16) -> Window {
        let to = (history.last_t() - 1.0).max(history.first_t());
        Window { from: to - f64::from(minutes) * 60.0 + 1.0, to }
    }

    /// Without the time before anything was received.
    pub fn known(self, history: &History) -> Window {
        Window { from: self.from.max(history.first_t()).min(self.to), ..self }
    }

    pub fn x(self, t: f64) -> f64 {
        (t - self.from) / (self.to - self.from).max(1.0) * 100.0
    }

    pub fn has(self, t: f64) -> bool {
        t >= self.from && t <= self.to
    }

    /// The values in it, one a second, and the time of the first.
    pub fn values(self, history: &History, param: Param) -> (f64, &[f64]) {
        let from = self.from.max(history.first_t());
        (from, history.between(param, from, self.to))
    }

    /// The true lowest and highest value in it.
    pub fn range(self, history: &History, param: Param) -> Option<(f64, f64)> {
        history.range(param, self.from, self.to)
    }
}

/// How many pieces a drawing has, by the size of its card.
pub fn room(size: Size) -> usize {
    match size {
        Size::S => 60,
        Size::M => 120,
        Size::L => 180,
    }
}

/// How many times stand along the foot.
pub fn time_marks(size: Size) -> usize {
    match size {
        Size::S => 3,
        Size::M => 4,
        Size::L => 6,
    }
}

#[derive(Clone, PartialEq, Debug)]
pub struct Course {
    pub pieces: Vec<Piece>,
    /// Longest pause that is nothing unusual, as a part of the window.
    pause: f64,
}

impl Course {
    pub fn of(history: &History, param: Param, window: Window, count: usize) -> Course {
        let (start, values) = window.values(history, param);
        let seconds = window.to - window.from + 1.0;
        // Whole seconds, so that a piece does not change while time goes on.
        let size = (seconds / count as f64).ceil().max(1.0);
        let pieces = pieces(start, values, size, window, |from, to| history.range(param, from, to));
        Course { pieces, pause: history.usual_pause(param).max(size * 1.5) / seconds }
    }

    pub fn range(&self, least: f64) -> Option<Range> {
        Range::around(self.pieces.iter().flat_map(|piece| [piece.low, piece.high]), least)
    }

    /// The line, with gaps where nothing arrived for too long.
    pub fn line(&self, y: impl Fn(f64) -> f64) -> String {
        let mut path = String::new();
        let mut before: Option<f64> = None;
        for piece in &self.pieces {
            let joins = before.is_some_and(|at| piece.at - at <= self.pause);
            let _ = write!(path, "{}{:.1} {:.1}", if joins { 'L' } else { 'M' }, piece.at * 100.0, y(piece.mean));
            before = Some(piece.at);
        }
        path
    }

    /// Pieces without a pause in between.
    fn runs(&self) -> impl Iterator<Item = &[Piece]> {
        self.pieces.chunk_by(|a, b| b.at - a.at <= self.pause)
    }

    /// From the true lowest to the true highest values.
    pub fn band(&self, y: impl Fn(f64) -> f64) -> String {
        let mut path = String::new();
        for run in self.runs().filter(|run| run.len() > 1) {
            let there = run.iter().map(|piece| (piece.at, piece.high));
            let back = run.iter().rev().map(|piece| (piece.at, piece.low));
            for (i, (at, value)) in there.chain(back).enumerate() {
                let _ = write!(path, "{}{:.1} {:.1}", if i == 0 { 'M' } else { 'L' }, at * 100.0, y(value));
            }
            path.push('Z');
        }
        path
    }

    /// Between the line and the foot.
    pub fn area(&self, y: impl Fn(f64) -> f64) -> String {
        let mut path = String::new();
        for run in self.runs().filter(|run| run.len() > 1) {
            let (Some(first), Some(last)) = (run.first(), run.last()) else { continue };
            let _ = write!(path, "M{:.1} 100", first.at * 100.0);
            for piece in run {
                let _ = write!(path, "L{:.1} {:.1}", piece.at * 100.0, y(piece.mean));
            }
            let _ = write!(path, "L{:.1} 100Z", last.at * 100.0);
        }
        path
    }

    /// A small line without any numbers.
    pub fn spark(&self, tone: Tone, least: f64) -> Option<Drawing> {
        let range = self.range(least)?;
        let mut drawing = Drawing::default();
        drawing.add(tone, Style::Shade, self.band(|v| range.y(v)));
        drawing.add(tone, Style::Line, self.line(|v| range.y(v)));
        Some(drawing)
    }
}

fn pieces(
    start: f64,
    values: &[f64],
    size: f64,
    window: Window,
    range: impl Fn(f64, f64) -> Option<(f64, f64)>,
) -> Vec<Piece> {
    // The first piece can be a part of one, so that all others are whole.
    let first = ((start / size).floor() + 1.0) * size - start;
    let (head, rest) = values.split_at_checked(first as usize).unwrap_or((values, &[]));
    let seconds = window.to - window.from + 1.0;
    let mut t = start;
    let mut all = vec![];
    for chunk in std::iter::once(head).chain(rest.chunks(size as usize)) {
        let at = (t - window.from + chunk.len() as f64 / 2.0) / seconds;
        let begin = t;
        t += chunk.len() as f64;
        if let (Some((low, high)), Some(mean)) = (range(begin, t - 1.0), mean(chunk)) {
            all.push(Piece { at, low, high, mean });
        }
    }
    all
}

/// Smallest range that is worth a picture, so that plain noise does not look like
/// a change.
pub fn least_range(param: Param) -> f64 {
    let step = 10f64.powi(-(param.decimals as i32));
    ((param.swing + param.noise) * 3.0).max(step * 4.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::numbers::lowest_and_highest;

    #[test]
    fn pieces_keep_peaks_and_stay_where_they_are() {
        let mut values = vec![1.0f64; 100];
        values[37] = 9.0;
        values[60..80].fill(f64::NAN);
        let window = Window { from: 1000.0, to: 1099.0 };
        let range = |from: f64, to: f64| lowest_and_highest(&values[from as usize - 1000..=to as usize - 1000]);
        let all = pieces(1000.0, &values, 10.0, window, range);
        assert_eq!(all.len(), 8);
        assert_eq!(all.iter().map(|p| p.high).fold(0.0, f64::max), 9.0);
        // Ten seconds later the same values are in the same pieces.
        let later = Window { from: 1010.0, to: 1109.0 };
        let moved = pieces(1010.0, &values[10..], 10.0, later, range);
        assert_eq!((all[3].mean, all[3].high), (moved[2].mean, moved[2].high));
        let course = Course { pieces: all, pause: 0.15 };
        assert_eq!(course.line(|v| v).matches('M').count(), 2);
        assert_eq!((course.band(|v| v).matches('Z').count(), course.area(|v| v).matches('Z').count()), (2, 2));
    }
}
