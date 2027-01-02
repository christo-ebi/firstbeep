//! The statistics behind the cards. All of them skip what is not a number, which
//! stands for a second without a value.

fn known(values: &[f64]) -> impl Iterator<Item = f64> + '_ {
    values.iter().filter(|v| !v.is_nan()).copied()
}

pub fn mean(values: &[f64]) -> Option<f64> {
    let (sum, count) = known(values).fold((0.0, 0usize), |(sum, n), v| (sum + v, n + 1));
    (count > 0).then(|| sum / count as f64)
}

/// Mean, and how far the values usually are from it.
pub fn spread(values: &[f64]) -> Option<(f64, f64)> {
    let mean = mean(values)?;
    let (sum, count) = known(values).fold((0.0, 0usize), |(sum, n), v| (sum + (v - mean).powi(2), n + 1));
    Some((mean, (sum / count as f64).sqrt()))
}

pub fn lowest_and_highest(values: &[f64]) -> Option<(f64, f64)> {
    known(values).fold(None, |range, v| {
        let (low, high) = range.unwrap_or((v, v));
        Some((f64::min(low, v), f64::max(high, v)))
    })
}

/// The values below which these parts of all values lie. Parts go from 0 to 1.
pub fn quantiles<const N: usize>(values: &[f64], parts: [f64; N]) -> Option<[f64; N]> {
    let mut sorted: Vec<f64> = values.iter().copied().filter(|v| !v.is_nan()).collect();
    sorted.sort_by(f64::total_cmp);
    let last = sorted.len().checked_sub(1)?;
    let at = |part: f64| sorted.get((part * last as f64).round() as usize).map_or(f64::NAN, |v| *v);
    Some(parts.map(at))
}

/// How many values lie in each of `count` equal parts of a range.
pub fn histogram(values: &[f64], low: f64, high: f64, count: usize) -> Vec<usize> {
    let mut bins = vec![0; count];
    for value in known(values) {
        let at = ((value - low) / (high - low) * count as f64).floor().clamp(0.0, count as f64 - 1.0);
        if let Some(bin) = bins.get_mut(at as usize) {
            *bin += 1;
        }
    }
    bins
}

/// A straight line through values, one a second.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Trend {
    /// Height at the last second.
    pub end: f64,
    /// Change in a second.
    pub slope: f64,
    /// How far the values usually are from the line.
    pub noise: f64,
    /// How many seconds it covers.
    pub seconds: f64,
    /// How many independent values it rests on. Fewer than there are, if each is much
    /// like the one before.
    pub weight: f64,
}

impl Trend {
    /// How unsure the change over the whole time is, as a standard deviation.
    pub fn doubt(self) -> f64 {
        self.noise * (12.0 / self.weight).sqrt()
    }

    /// How unsure a value is so many seconds after the end: its own noise, and what is not
    /// known about height and slope of the line.
    pub fn doubt_at(self, ahead: f64) -> f64 {
        let away = 0.5 + ahead / self.seconds.max(1.0);
        self.noise * (1.0 + (1.0 + 12.0 * away * away) / self.weight).sqrt()
    }
}

/// The line with the least squares. None for fewer than ten values.
pub fn trend(values: &[f64]) -> Option<Trend> {
    let last = values.len().checked_sub(1)? as f64;
    let points = || values.iter().enumerate().filter(|(_, v)| !v.is_nan()).map(|(i, v)| (i as f64 - last, *v));
    let count = points().count();
    if count < 10 {
        return None;
    }
    let n = count as f64;
    let (x, y) = points().fold((0.0, 0.0), |(x, y), p| (x + p.0 / n, y + p.1 / n));
    let (xx, xy) = points().fold((0.0, 0.0), |(xx, xy), p| (xx + (p.0 - x).powi(2), xy + (p.0 - x) * (p.1 - y)));
    let slope = if xx > 0.0 { xy / xx } else { 0.0 };
    let end = y - slope * x;
    let rest: Vec<f64> = points().map(|p| p.1 - end - slope * p.0).collect();
    let square = rest.iter().map(|v| v * v).sum::<f64>();
    let next = rest.iter().zip(rest.iter().skip(1)).map(|(a, b)| a * b).sum::<f64>();
    let alike = if square > 0.0 { (next / square).clamp(0.0, 0.999) } else { 0.0 };
    let weight = (n * (1.0 - alike) / (1.0 + alike)).max(3.0);
    Some(Trend { end, slope, noise: (square / n).sqrt(), seconds: last, weight })
}

/// Each value together with those before it, which count less and less. `weight` is
/// that of the newest one. What statisticians call EWMA.
pub fn smooth(values: impl Iterator<Item = f64>, weight: f64) -> Vec<f64> {
    let mut before = None;
    let next = |value: f64| {
        let now = before.map_or(value, |b: f64| b + weight * (value - b));
        before = Some(now);
        now
    };
    values.map(next).collect()
}

/// How often values went beyond a limit. Like the monitor of the limits, it counts
/// only what stays there for `hold` values in a row, and is back as long in between.
pub fn crossings(values: &[f64], is_beyond: impl Fn(f64) -> bool, hold: usize) -> usize {
    let (mut count, mut is_out, mut in_a_row) = (0, false, 0);
    for value in known(values) {
        in_a_row = if is_beyond(value) == is_out { 0 } else { in_a_row + 1 };
        if in_a_row >= hold {
            (is_out, in_a_row) = (!is_out, 0);
            count += usize::from(is_out);
        }
    }
    count
}

/// Values with their gaps closed by straight lines. None without any value.
fn closed(values: &[f64]) -> Option<Vec<f64>> {
    let first = known(values).next()?;
    let mut all = vec![first; values.len()];
    let mut before: Option<(usize, f64)> = None;
    for (at, value) in values.iter().enumerate().filter(|(_, v)| !v.is_nan()) {
        let value = *value;
        let (from, start) = before.unwrap_or((at, value));
        for (i, slot) in all.iter_mut().enumerate().take(at + 1).skip(from) {
            let part = if at > from { (i - from) as f64 / (at - from) as f64 } else { 1.0 };
            *slot = start + (value - start) * part;
        }
        before = Some((at, value));
    }
    let (last, end) = before?;
    all.iter_mut().skip(last).for_each(|slot| *slot = end);
    Some(all)
}

/// How strongly each rhythm is in values, one a second. The first is once in the
/// whole time, each next one once more often, and the last every two seconds.
pub fn spectrum(values: &[f64]) -> Vec<f64> {
    let (Some(all), Some(line)) = (closed(values), trend(values)) else { return vec![] };
    let n = all.len();
    let last = n as f64 - 1.0;
    // Without its slope, and fading at both ends, which would else look like rhythms.
    let fade = |i: usize| 0.5 - 0.5 * (std::f64::consts::TAU * i as f64 / last).cos();
    let level = |i: usize| line.end + line.slope * (i as f64 - last);
    let clean: Vec<f64> = all.iter().enumerate().map(|(i, v)| (v - level(i)) * fade(i)).collect();
    let strength = |k: usize| {
        // Goertzel: one multiplication a value, and no table.
        let turn = 2.0 * (std::f64::consts::TAU * k as f64 / n as f64).cos();
        let (a, b) = clean.iter().fold((0.0, 0.0), |(a, b), v| (v + turn * a - b, a));
        (a * a + b * b - turn * a * b).max(0.0).sqrt() * 4.0 / n as f64
    };
    (1..=n / 2).map(strength).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const GAP: f64 = f64::NAN;

    #[test]
    fn gaps_count_for_nothing() {
        let values = [1.0, GAP, 3.0];
        assert_eq!((mean(&values), mean(&[GAP])), (Some(2.0), None));
        assert_eq!((spread(&values), lowest_and_highest(&values)), (Some((2.0, 1.0)), Some((1.0, 3.0))));
        assert_eq!((spread(&[]), lowest_and_highest(&[]), trend(&[])), (None, None, None));
    }

    #[test]
    fn quantiles_and_histogram_agree_with_counting() {
        let values: Vec<f64> = (0..=100).rev().map(|v| v as f64).collect();
        assert_eq!(quantiles(&values, [0.0, 0.5, 0.95, 1.0]), Some([0.0, 50.0, 95.0, 100.0]));
        assert_eq!(histogram(&values, 0.0, 100.0, 4), [25, 25, 25, 26]);
        // What lies outside belongs to the last part on that side.
        assert_eq!(histogram(&[-9.0, 999.0], 0.0, 1.0, 2), [1, 1]);
        assert_eq!(quantiles(&[GAP], [0.5]), None);
    }

    #[test]
    fn a_line_is_found_in_noise_and_gaps() {
        let noisy = |i: usize| {
            if i.is_multiple_of(7) { GAP } else { 10.0 + 0.5 * i as f64 + if i.is_multiple_of(2) { 0.1 } else { -0.1 } }
        };
        let values: Vec<f64> = (0..=60).map(noisy).collect();
        let found = trend(&values).unwrap();
        assert!((found.slope - 0.5).abs() < 0.01 && (found.end - 40.0).abs() < 0.1, "{found:?}");
        assert!((found.noise - 0.1).abs() < 0.02, "{found:?}");
        assert_eq!(trend(&[1.0; 9]), None);
    }

    #[test]
    fn only_what_stays_beyond_a_limit_counts() {
        let values = [1.0, 9.0, 1.0, 9.0, 9.0, 9.0, GAP, 9.0, 1.0, 9.0, 1.0, 1.0, 1.0, 9.0, 9.0, 9.0];
        assert_eq!(crossings(&values, |v| v > 5.0, 3), 2);
        assert_eq!((crossings(&values, |v| v > 50.0, 3), crossings(&[], |_| true, 3)), (0, 0));
    }

    #[test]
    fn a_rhythm_is_found_under_a_slope_and_over_gaps() {
        let value = |i: usize| i as f64 * 0.01 + 2.0 * (std::f64::consts::TAU * i as f64 / 8.0).sin();
        let values: Vec<f64> = (0..400).map(|i| if i % 50 == 7 { GAP } else { value(i) }).collect();
        let found = spectrum(&values);
        let (at, strength) = found.iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1)).unwrap();
        // Fifty times in 400 seconds.
        assert_eq!(at + 1, 50);
        assert!((strength - 2.0).abs() < 0.2, "{strength}");
        assert!(spectrum(&[GAP; 50]).is_empty());
    }

    #[test]
    fn smoothing_follows_slowly() {
        let values = smooth([0.0, 0.0, 10.0, 10.0].into_iter(), 0.5);
        assert_eq!(values, [0.0, 0.0, 5.0, 7.5]);
    }
}
