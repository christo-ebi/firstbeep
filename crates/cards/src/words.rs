//! Short texts that several cards use.

use firstbeep_core::format;
use firstbeep_core::mission::Param;

use crate::numbers::mean;

/// Seconds that are averaged, so that noise is not taken for a change.
const STEADY: usize = 5;

/// From the beginning to the end of some values, and how much that is.
pub fn change(values: &[f32]) -> Option<f64> {
    let first = values.iter().position(|v| !v.is_nan())?;
    let last = values.iter().rposition(|v| !v.is_nan())? + 1;
    let begin = mean(values.get(first..(first + STEADY).min(last))?)?;
    let end = mean(values.get(last.saturating_sub(STEADY).max(first)..last)?)?;
    Some(end - begin)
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
pub fn change_text(param: Param, values: &[f32], minutes: u16) -> String {
    let Some(change) = change(values).filter(|_| param.is_number()) else { return String::new() };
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
        let rising: Vec<f32> = (0..3600).map(|i| 1.0 + i as f32 / 3600.0).collect();
        assert_eq!(change_text(BUS_I, &rising, 60), "+1.00 A ↗ in 1 h");
        assert_eq!(change_text(BUS_I, &rising[..600], 60), "+0.17 A ↗ in 10 min");
        assert_eq!(change_text(BUS_I, &[2.0; 300], 5), "0.00 A → in 5 min");
        assert_eq!(
            (change_text(MODE, &[1.0; 9], 5), change_text(BUS_I, &[f32::NAN], 5)),
            (String::new(), String::new())
        );
        assert_eq!(signed(BUS_I, -0.5), "−0.50 A");
    }
}
