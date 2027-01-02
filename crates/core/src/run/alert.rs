use crate::language::{Condition, Entry, read_entry};

/// Seconds a condition must be false before it can raise the alert again, so that noise
/// raises it only once. Together with the second in which it ended, five.
const CLEAR_AFTER: u8 = 4;

/// A standing condition that reports once each time it becomes true.
#[derive(Clone, PartialEq, Debug)]
pub struct Alert {
    pub condition: Condition,
    pub is_active: bool,
    /// When it was last raised.
    pub raised: Option<f64>,
    clear: u8,
}

impl Alert {
    pub fn new(condition: Condition) -> Alert {
        Alert { condition, is_active: false, raised: None, clear: 0 }
    }

    /// A line for each: whether it is active, when it was raised, and what for.
    pub fn list_to_text(alerts: &[Alert]) -> String {
        let line = |alert: &Alert| {
            let raised = alert.raised.map_or(String::new(), |t| t.to_string());
            format!("{}\t{raised}\t{}\n", u8::from(alert.is_active), alert.condition.source())
        };
        alerts.iter().map(line).collect()
    }

    pub fn list_from_text(text: &str) -> Vec<Alert> {
        let read = |line: &str| {
            let [is_active, raised, condition] = line.split('\t').collect::<Vec<_>>()[..] else { return None };
            let Ok(Entry::Alert(condition)) = read_entry(&format!("alert {condition}"), None) else { return None };
            Some(Alert { is_active: is_active == "1", raised: raised.parse().ok(), ..Alert::new(condition) })
        };
        text.lines().filter_map(read).collect()
    }

    /// Takes one sample. True when the alert should be raised.
    pub fn feed(&mut self, value: f64, t: f64) -> bool {
        if value.is_nan() {
            return false;
        }
        if self.condition.holds(value) {
            self.clear = 0;
            if !self.is_active {
                self.is_active = true;
                self.raised = Some(t);
                return true;
            }
        } else if self.is_active {
            self.clear += 1;
            if self.clear >= CLEAR_AFTER {
                self.is_active = false;
                self.clear = 0;
            }
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn alerts_are_raised_once_per_crossing_and_ignore_gaps() {
        let Ok(Entry::Alert(condition)) = read_entry("alert BUS_V < 27", None) else { panic!() };
        let mut alert = Alert::new(condition);
        let mut raised = |values: &[f64]| values.iter().filter(|v| alert.feed(**v, 0.0)).count();
        assert_eq!(raised(&[28.0, f64::NAN, 26.9, 27.1, 26.8, 27.1, 26.9]), 1);
        assert_eq!(raised(&[28.0, 28.0, 28.0, 28.0, 28.0, 26.0]), 1);
        let all = vec![alert];
        assert_eq!(Alert::list_from_text(&Alert::list_to_text(&all)), all);
        assert!(Alert::list_from_text("x\n1\t\tNO < 2\n").is_empty());
    }
}
