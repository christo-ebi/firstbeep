//! What charts show beyond the usual. All of it is off until someone asks for it,
//! and then stays so in this browser.

use super::storage::load;

/// Hours and minutes that can lie between a line and the earlier one behind it.
pub const EARLIER: [(u16, &str); 4] = [(5, "5 min"), (15, "15 min"), (60, "1 h"), (120, "2 h")];

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Extra {
    /// The line uses the whole height. Limits can be out of sight.
    Fit,
    /// Marks the lowest and the highest value.
    Extremes,
    /// The same value from an earlier time, behind the line.
    Earlier,
    /// Modes and switches below the chart.
    Switches,
    /// All there is on record, in a strip.
    Overview,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Extras {
    shown: u8,
    /// Minutes between the line and the earlier one.
    pub earlier: u16,
}

impl Extras {
    pub fn has(self, extra: Extra) -> bool {
        self.shown & 1 << extra as u8 != 0
    }

    pub fn toggle(&mut self, extra: Extra) {
        self.shown ^= 1 << extra as u8;
    }

    pub fn count(self) -> u32 {
        self.shown.count_ones()
    }

    /// Seconds to the earlier line, if it is shown.
    pub fn shift(self) -> Option<f64> {
        self.has(Extra::Earlier).then(|| f64::from(self.earlier) * 60.0)
    }

    pub(super) fn to_text(self) -> String {
        format!("{} {}", self.shown, self.earlier)
    }

    fn from_text(text: &str) -> Option<Extras> {
        let (shown, earlier) = text.split_once(' ')?;
        let earlier = earlier.parse().ok().filter(|m| EARLIER.iter().any(|(own, _)| own == m))?;
        Some(Extras { shown: shown.parse::<u8>().ok()? & 0b1_1111, earlier })
    }

    pub(super) fn saved() -> Extras {
        load("chart-extras").and_then(|text| Extras::from_text(&text)).unwrap_or(Extras { shown: 0, earlier: 60 })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_choice_is_kept_and_nonsense_is_not() {
        let mut extras = Extras::from_text("0 60").unwrap();
        assert_eq!((extras.count(), extras.shift()), (0, None));
        extras.toggle(Extra::Earlier);
        extras.toggle(Extra::Overview);
        assert_eq!((extras.count(), extras.shift()), (2, Some(3600.0)));
        assert!(Extras::from_text(&extras.to_text()) == Some(extras));
        for odd in ["", "x 60", "1 61", "1"] {
            assert!(Extras::from_text(odd).is_none(), "{odd}");
        }
    }
}
