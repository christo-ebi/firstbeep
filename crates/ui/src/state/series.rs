//! The lines on a chart: which parameters, and in which colours.

use firstbeep_core::mission::Param;

/// Most lines that stay readable on one chart.
pub const MAX_LINES: usize = 6;

/// A parameter and its colour. The colour stays with the parameter when others
/// are added or removed.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ChartLine {
    pub param: Param,
    pub colour: u8,
}

/// The first colour is kept for the parameter that leads a subsystem's chart.
pub const LEAD_COLOUR: u8 = 0;

fn free_colour(lines: &[ChartLine], first: u8) -> Option<u8> {
    (first..MAX_LINES as u8).find(|colour| lines.iter().all(|l| l.colour != *colour))
}

/// Adds or removes a parameter. `lead` is the parameter that is always shown.
pub fn toggle(lines: &mut Vec<ChartLine>, param: Param, lead: Option<Param>) {
    if let Some(at) = lines.iter().position(|l| l.param == param) {
        lines.remove(at);
        return;
    }
    let first = u8::from(lead.is_some());
    if let Some(colour) = free_colour(lines, first) {
        lines.push(ChartLine { param, colour });
    }
}

/// `EPS.BAT_TEMP:0,COM.RSSI:1`, for links and storage.
pub fn to_text(lines: &[ChartLine]) -> String {
    let texts = lines.iter().map(|l| format!("{}:{}", l.param.path(), l.colour));
    texts.collect::<Vec<_>>().join(",")
}

/// Reads such a text. Unknown parameters are left out, and colours that are
/// missing or taken are chosen anew.
pub fn from_text(text: &str) -> Vec<ChartLine> {
    let mut lines: Vec<ChartLine> = vec![];
    for part in text.split(',') {
        let (path, colour) = part.split_once(':').unwrap_or((part, ""));
        let Some(param) = Param::by_path(path).filter(|p| lines.iter().all(|l| l.param != *p)) else { continue };
        let is_free = |c: &u8| usize::from(*c) < MAX_LINES && lines.iter().all(|l| l.colour != *c);
        let wanted = colour.parse().ok().filter(is_free);
        if let Some(colour) = wanted.or_else(|| free_colour(&lines, 0)) {
            lines.push(ChartLine { param, colour });
        }
    }
    lines
}

#[cfg(test)]
mod tests {
    use firstbeep_core::mission::demo::params::{BUS_I, BUS_V, CPU, RSSI};

    use super::*;

    #[test]
    fn colours_stay_with_their_parameter() {
        let mut lines = vec![];
        [BUS_V, CPU, RSSI].into_iter().for_each(|p| toggle(&mut lines, p, None));
        toggle(&mut lines, CPU, None);
        toggle(&mut lines, BUS_I, None);
        let got: Vec<_> = lines.iter().map(|l| (l.param, l.colour)).collect();
        assert_eq!(got, [(BUS_V, 0), (RSSI, 2), (BUS_I, 1)]);
    }

    #[test]
    fn there_is_a_limit_and_the_lead_keeps_its_colour() {
        let mut lines = vec![];
        Param::all().skip(1).for_each(|p| toggle(&mut lines, p, Param::all().next()));
        assert_eq!(lines.len(), MAX_LINES - 1);
        assert!(lines.iter().all(|l| l.colour != LEAD_COLOUR));
    }

    #[test]
    fn links_round_trip_and_ignore_nonsense() {
        let lines = from_text("EPS.BAT_TEMP:0,COM.RSSI:3,NOPE.X:1,EPS.BAT_TEMP:2,ADC.WHEEL:3,THM.RF_T");
        assert_eq!(lines.iter().map(|l| l.colour).collect::<Vec<_>>(), [0, 3, 1, 2]);
        assert_eq!(from_text(&to_text(&lines)), lines);
        assert!(from_text("").is_empty());
    }
}
