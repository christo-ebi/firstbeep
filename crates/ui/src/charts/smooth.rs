//! Turns raw samples into a smooth line without hiding anything: each point is
//! the average of a short bucket and carries the bucket's true low and high.

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Pt {
    pub t: f64,
    pub mean: f64,
    pub lo: f64,
    pub hi: f64,
}

/// Bucket length in seconds so that points sit about `px` pixels apart.
pub fn bucket_size(span: f64, width: f64, px: f64) -> f64 {
    (span / (width / px).max(1.0)).round().max(1.0)
}

/// Middle of the bucket that `t` falls in.
pub fn bucket_mid(t: f64, size: f64) -> f64 {
    (t / size).floor() * size + (size - 1.0) / 2.0
}

pub fn point(t: f64, values: &[f64]) -> Option<Pt> {
    let (lo, hi) = (values.iter().copied().reduce(f64::min)?, values.iter().copied().reduce(f64::max)?);
    Some(Pt { t, mean: values.iter().sum::<f64>() / values.len() as f64, lo, hi })
}

/// Splits samples (one per second, first at `t0`) into runs without longer
/// pauses and averages each run in buckets aligned to absolute time, so points
/// do not shimmer as the chart scrolls. The final point always sits on the
/// newest sample.
///
/// `bridged` is the longest pause that the line crosses, in samples. A lost packet
/// or two is marked below the chart; a longer silence breaks the line.
pub fn runs(samples: &[f64], t0: f64, size: f64, bridged: usize) -> Vec<Vec<Pt>> {
    unbroken(samples, bridged).into_iter().map(|(from, run)| average(run, t0 + from as f64, size)).collect()
}

/// Widens a point to what the value really did around it, also within a second.
pub fn widen(point: Pt, size: f64, range: impl Fn(f64, f64) -> Option<(f64, f64)>) -> Pt {
    let from = (point.t / size).floor() * size;
    let (lo, hi) = range(from, from + size - 1.0).unwrap_or((point.lo, point.hi));
    Pt { lo: point.lo.min(lo), hi: point.hi.max(hi), ..point }
}

fn average(run: &[f64], start: f64, size: f64) -> Vec<Pt> {
    let known = run.iter().enumerate().filter(|(_, v)| !v.is_nan()).map(|(i, v)| (start + i as f64, *v));
    let mut points: Vec<Pt> = vec![];
    let mut bucket: Vec<f64> = vec![];
    let mut key = f64::NAN;
    for (t, value) in known {
        let own = (t / size).floor();
        if own != key {
            points.extend(point(key * size + (size - 1.0) / 2.0, &bucket));
            bucket.clear();
        }
        key = own;
        bucket.push(value);
    }
    let last = start + run.len() as f64 - 1.0;
    if size > 1.0 {
        // Unfinished bucket: use a full trailing window instead, so the end of
        // the line is as smooth as the rest.
        let tail = run.iter().rev().take(size as usize).filter(|v| !v.is_nan());
        bucket = tail.copied().collect();
        // A run that starts inside a bucket must not draw before its data.
        if let Some(first) = points.first_mut() {
            first.t = first.t.max(start);
        }
        points.pop_if(|p| p.t >= last);
    }
    points.extend(point(last, &bucket));
    points
}

/// Stretches of samples without a longer pause, each with its first position.
/// They begin and end with a value.
fn unbroken(samples: &[f64], bridged: usize) -> Vec<(usize, &[f64])> {
    let mut found: Vec<(usize, usize)> = vec![];
    for (i, _) in samples.iter().enumerate().filter(|(_, v)| !v.is_nan()) {
        match found.last_mut() {
            Some((_, end)) if i - *end <= bridged.saturating_add(1) => *end = i,
            _ => found.push((i, i)),
        }
    }
    found.into_iter().filter_map(|(from, to)| Some((from, samples.get(from..=to)?))).collect()
}

/// Slopes for a monotone cubic through the points: smooth, and never higher
/// or lower than the points themselves.
pub fn slopes(points: &[(f64, f64)]) -> Vec<f64> {
    // Width and steepness of each piece between two points.
    let pieces: Vec<(f64, f64)> = points
        .iter()
        .zip(points.iter().skip(1))
        .map(|(a, b)| (b.0 - a.0, (b.1 - a.1) / (b.0 - a.0).max(1e-9)))
        .collect();
    let (Some(first), Some(last)) = (pieces.first(), pieces.last()) else { return vec![0.0; points.len()] };
    let inner = pieces.iter().zip(pieces.iter().skip(1)).map(|((h0, d0), (h1, d1))| {
        if d0 * d1 <= 0.0 {
            return 0.0;
        }
        let (w0, w1) = (2.0 * h1 + h0, h1 + 2.0 * h0);
        (w0 + w1) / (w0 / d0 + w1 / d1)
    });
    std::iter::once(first.1).chain(inner).chain(std::iter::once(last.1)).collect()
}

/// Height of the curve at `x`, or `None` outside it.
pub fn curve_at(points: &[(f64, f64)], slopes: &[f64], x: f64) -> Option<f64> {
    let mut ends = points.iter().zip(slopes);
    let mut from = ends.next()?;
    for to in ends {
        let ((x0, y0), (x1, y1)) = (*from.0, *to.0);
        if x >= x0 && x <= x1 {
            let width = x1 - x0;
            if width <= 0.0 {
                return Some(y0);
            }
            let s = (x - x0) / width;
            let (s2, s3) = (s * s, s * s * s);
            return Some(
                (2.0 * s3 - 3.0 * s2 + 1.0) * y0
                    + (s3 - 2.0 * s2 + s) * width * from.1
                    + (3.0 * s2 - 2.0 * s3) * y1
                    + (s3 - s2) * width * to.1,
            );
        }
        from = to;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_single_spike_survives_smoothing() {
        let mut s = vec![20.0f64; 100];
        s[43] = 90.0;
        let r = runs(&s, 1000.0, 8.0, 2);
        assert_eq!(r.len(), 1);
        let peak = r[0].iter().map(|p| p.hi).fold(0.0, f64::max);
        assert_eq!(peak, 90.0);
        assert!(r[0].iter().all(|p| p.mean < 30.0));
    }

    #[test]
    fn gaps_split_the_line() {
        let mut s = vec![1.0f64; 60];
        s[20..25].fill(f64::NAN);
        let r = runs(&s, 0.0, 8.0, 2);
        assert_eq!(r.len(), 2);
        assert!(r[0].last().unwrap().t <= 19.0);
        assert!(r[1][0].t >= 25.0);
        assert_eq!(r[1].last().unwrap().t, 59.0);
        for run in &r {
            assert!(run.windows(2).all(|w| w[0].t < w[1].t), "{run:?}");
        }
    }

    #[test]
    fn single_lost_samples_do_not_break_the_line() {
        let mut s = vec![1.0f64; 60];
        s[20..22].fill(f64::NAN);
        for size in [1.0, 8.0] {
            let r = runs(&s, 0.0, size, 2);
            assert_eq!(r.len(), 1);
            assert!(r[0].iter().all(|p| p.mean == 1.0));
        }
    }

    #[test]
    fn buckets_do_not_move_when_the_window_scrolls() {
        let s: Vec<f64> = (0..200).map(|i| (i as f64 * 0.3).sin()).collect();
        let a = runs(&s, 0.0, 8.0, 2);
        let b = runs(&s[8..], 8.0, 8.0, 2);
        assert_eq!(a[0][5], b[0][4]);
    }

    #[test]
    fn size_one_is_the_raw_data() {
        let s = [3.0f64, 5.0, 4.0];
        let r = runs(&s, 7.0, 1.0, 2);
        assert_eq!(r[0].iter().map(|p| (p.t, p.mean)).collect::<Vec<_>>(), [(7.0, 3.0), (8.0, 5.0), (9.0, 4.0)]);
    }

    #[test]
    fn the_curve_never_overshoots() {
        let p: Vec<(f64, f64)> =
            [0.0, 0.0, 10.0, 10.0, 2.0, 9.0].iter().enumerate().map(|(i, y)| (i as f64, *y)).collect();
        let m = slopes(&p);
        for k in 0..=500 {
            let x = k as f64 / 100.0;
            let i = (x as usize).min(4);
            let (lo, hi) = (p[i].1.min(p[i + 1].1), p[i].1.max(p[i + 1].1));
            let y = curve_at(&p, &m, x).unwrap();
            assert!(y >= lo - 1e-9 && y <= hi + 1e-9, "x {x}: {y} outside {lo}..{hi}");
        }
    }
}
