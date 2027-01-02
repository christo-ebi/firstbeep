//! Short texts that several cards use.

use firstbeep_core::format;
use firstbeep_core::mission::Param;

/// From the first of some values to the one that is shown as the present one. To the last
/// of them if there is none, as in the past.
pub fn change(values: &[f64], latest: f64) -> Option<f64> {
    let mut known = values.iter().copied().filter(|v| !v.is_nan());
    let first = known.next()?;
    let last = known.next_back().unwrap_or(first);
    Some(if latest.is_finite() { latest } else { last } - first)
}

/// `+0.40 A`. Nothing for a mode or switch.
pub fn signed(param: Param, change: f64) -> String {
    let text = param.text(change);
    let is_more = change > 0.0 && text.chars().any(|c| c.is_ascii_digit() && c != '0');
    if is_more { format!("+{text}") } else { text }
}

pub fn arrow(param: Param, change: f64) -> &'static str {
    let is_nothing = param.number(change).chars().all(|c| c == '0' || c == '.');
    match () {
        () if is_nothing => "→",
        () if change > 0.0 => "↗",
        () => "↘",
    }
}

/// `+0.40 A ↗ in 1 h`
pub fn change_text(param: Param, values: &[f64], latest: f64, minutes: u16) -> String {
    let Some(change) = change(values, latest).filter(|_| param.is_number()) else { return String::new() };
    let seconds = (f64::from(minutes) * 60.0).min(values.len() as f64);
    let span = if seconds < f64::from(minutes) * 60.0 - 60.0 {
        (seconds / 60.0).ceil() * 60.0
    } else {
        f64::from(minutes) * 60.0
    };
    format!("{} {} in {}", signed(param, change), arrow(param, change), format::span(span))
}

#[cfg(test)]
mod tests {
    use super::*;
    use firstbeep_core::mission::demo::params::{BUS_I, MODE};

    #[test]
    fn a_change_reads_well() {
        let rising: Vec<f64> = (0..3600).map(|i| 1.0 + i as f64 / 3600.0).collect();
        assert_eq!(change_text(BUS_I, &rising, f64::NAN, 60), "+1.00 A ↗ in 1 h");
        assert_eq!(change_text(BUS_I, &rising[..600], f64::NAN, 60), "+0.17 A ↗ in 10 min");
        assert_eq!(change_text(BUS_I, &[2.0; 300], 2.5, 5), "+0.50 A ↗ in 5 min");
        assert_eq!(
            (change_text(MODE, &[1.0; 9], 1.0, 5), change_text(BUS_I, &[f64::NAN], 1.0, 5)),
            (String::new(), String::new())
        );
        assert_eq!(signed(BUS_I, -0.5), "−0.50 A");
    }
}
