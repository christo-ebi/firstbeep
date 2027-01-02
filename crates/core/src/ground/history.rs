use std::collections::VecDeque;

use crate::limits::{HISTORY_CUT, HISTORY_SECONDS};
use crate::mission::{App, Contents, Param, Report, Table};

/// Seconds after which a value no longer counts as current, if its report comes
/// every second or more often.
const FRESH: f64 = 2.5;
/// Shortest silence that a line on a chart does not cross.
const SHORTEST_GAP: f64 = 3.0;
/// The same for reports that come less often, in periods. One may get lost.
const FRESH_PERIODS: f64 = 2.5;

/// Packets of one app in one second.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct PacketCounts {
    pub received: u16,
    /// Arrived with a wrong checksum.
    pub damaged: u16,
    /// Should have arrived and did not.
    pub lost: u16,
}

/// Several values in one second.
#[derive(Clone, Copy)]
struct Peak {
    t: f64,
    low: f64,
    high: f64,
    sum: f64,
    count: u32,
}

/// One entry per second, for as long as the charts reach back.
///
/// All lists are equally long: position 0 is the second [`History::first_t`].
pub struct History {
    first_t: f64,
    seconds: usize,
    /// One for each second: the value, or the average of several, so that what goes up and
    /// down within a second does not look like something slow. Of a mode or switch the last.
    values: Table<Param, Vec<f64>>,
    /// Only for seconds with more than one value, so that no short peak is lost.
    peaks: Table<Param, VecDeque<Peak>>,
    counts: Table<App, VecDeque<PacketCounts>>,
    /// For how many seconds each value is current. Without end for one that is
    /// only sent when it changes, as long as anything at all is received.
    fresh: Table<Param, f64>,
    /// Seconds between two values. Without end for one that is only sent when it changes.
    every: Table<Param, f64>,
    /// The second in which something was last received.
    heard: f64,
    /// The last value of all, and exactly when it arrived.
    newest: Table<Param, Option<(f64, f64)>>,
}

impl History {
    pub(super) fn new(start: f64) -> Self {
        let mut history = History {
            first_t: start,
            seconds: 0,
            values: Table::filled(|| Vec::with_capacity(HISTORY_SECONDS + 1)),
            peaks: Table::filled(VecDeque::new),
            counts: Table::filled(VecDeque::new),
            newest: Table::filled(|| None),
            fresh: Table::filled(|| FRESH),
            every: Table::filled(|| 1.0),
            heard: start,
        };
        history.open_second();
        history
    }

    pub fn first_t(&self) -> f64 {
        self.first_t
    }

    /// The second that is being filled.
    pub fn last_t(&self) -> f64 {
        self.first_t + self.seconds as f64 - 1.0
    }

    /// Adds the next second, still empty.
    pub(super) fn open_second(&mut self) {
        self.values.values_mut().for_each(|v| v.push(f64::NAN));
        self.counts.values_mut().for_each(|c| c.push_back(PacketCounts::default()));
        self.seconds += 1;
        // Cut in larger parts, and never below the full time.
        if self.seconds > HISTORY_SECONDS + HISTORY_CUT {
            self.values.values_mut().for_each(|v| drop(v.drain(..HISTORY_CUT.min(v.len()))));
            self.counts.values_mut().for_each(|c| drop(c.drain(..HISTORY_CUT.min(c.len()))));
            self.seconds -= HISTORY_CUT;
            self.first_t += HISTORY_CUT as f64;
            let first_t = self.first_t;
            self.peaks.values_mut().for_each(|peaks| drop(peaks.drain(..peaks.partition_point(|p| p.t < first_t))));
        }
    }

    /// Leaves the time up to `t` empty.
    pub(super) fn skip_to(&mut self, t: f64) {
        let missing = (t - self.last_t()).max(0.0);
        if missing >= HISTORY_SECONDS as f64 {
            // Nothing on record would still be visible.
            let fresh = std::mem::replace(&mut self.fresh, Table::filled(|| FRESH));
            let every = std::mem::replace(&mut self.every, Table::filled(|| 1.0));
            *self = History { fresh, every, ..History::new(t.floor()) };
            return;
        }
        (0..missing as usize).for_each(|_| self.open_second());
    }

    fn position(&self, t: f64) -> Option<usize> {
        let at = (t - self.first_t).floor();
        (at >= 0.0 && at < self.seconds as f64).then_some(at as usize)
    }

    /// Records a value.
    pub(super) fn store(&mut self, param: Param, t: f64, value: f64) {
        self.newest[param] = Some((t, value));
        let Some(slot) = self.position(t).and_then(|at| self.values[param].get_mut(at)) else { return };
        // Infinity has no place on a chart. It still counts as the present value.
        if !value.is_finite() {
            return;
        }
        let before = *slot;
        if before.is_nan() {
            *slot = value;
            return;
        }
        let (second, peaks) = (t.floor(), &mut self.peaks[param]);
        // Seconds are filled in order of time, except for what arrives with an old time.
        let at = peaks.partition_point(|peak| peak.t < second);
        if peaks.get(at).is_none_or(|peak| peak.t != second) {
            peaks.insert(at, Peak { t: second, low: before, high: before, sum: before, count: 1 });
        }
        let Some(peak) = peaks.get_mut(at) else { return };
        (peak.low, peak.high) = (peak.low.min(value), peak.high.max(value));
        (peak.sum, peak.count) = (peak.sum + value, peak.count + 1);
        *slot = if param.is_number() && peak.low != peak.high { peak.sum / f64::from(peak.count) } else { value };
    }

    fn counts_mut(&mut self, app: App, t: f64) -> Option<&mut PacketCounts> {
        let at = self.position(t)?;
        self.counts[app].get_mut(at)
    }

    pub(super) fn count_received(&mut self, app: Option<App>, t: f64, is_damaged: bool) {
        self.heard = self.heard.max(t.floor());
        if let Some(counts) = app.and_then(|app| self.counts_mut(app, t)) {
            let count = if is_damaged { &mut counts.damaged } else { &mut counts.received };
            *count = count.saturating_add(1);
        }
    }

    pub(super) fn count_lost(&mut self, app: App, t: f64, lost: u16) {
        if let Some(counts) = self.counts_mut(app, t) {
            counts.lost = counts.lost.saturating_add(lost);
        }
    }

    /// One that was missing has come after all.
    pub(super) fn find_late(&mut self, app: App, t: f64) {
        const LOOKED_AT: usize = 60;
        let Some(at) = self.position(t) else { return };
        let recent = (at.saturating_sub(LOOKED_AT)..=at).rev();
        for i in recent {
            if let Some(counts) = self.counts[app].get_mut(i).filter(|counts| counts.lost > 0) {
                counts.lost -= 1;
                return;
            }
        }
    }

    /// Now the sequence counts say how many packets a silence has swallowed. Until then
    /// there was only the guess of one each time that one was due.
    pub(super) fn correct_lost(&mut self, app: App, from: f64, to: f64, lost: u16) {
        let seconds = (to.floor() - from.floor()).clamp(1.0, HISTORY_SECONDS as f64) as u32;
        for i in 0..seconds {
            // Evenly over the silence, and all of them together.
            let share = |i: u32| u64::from(lost) * u64::from(i) / u64::from(seconds);
            if let Some(counts) = self.counts_mut(app, from.floor() + f64::from(i)) {
                counts.lost = (share(i + 1) - share(i)) as u16;
            }
        }
    }

    /// The current value. Not a number if the last one is too old.
    pub fn latest(&self, param: Param) -> f64 {
        let is_current = |t: f64| {
            let age = self.last_t() - t;
            age <= self.fresh[param] && (self.fresh[param].is_finite() || self.last_t() - self.heard <= SHORTEST_GAP)
        };
        // What is worked out is as old as what it is made of.
        if let Some(formula) = &param.formula
            && formula.params().any(|other| self.latest(other).is_nan())
        {
            return f64::NAN;
        }
        self.newest[param].filter(|(t, _)| is_current(*t)).map_or(f64::NAN, |(_, value)| value)
    }

    /// Seconds between two values, if they come regularly.
    pub fn usual_step(&self, param: Param) -> Option<f64> {
        Some(self.every[param]).filter(|seconds| seconds.is_finite())
    }

    /// The last value at a moment: one from then, or from before if it comes less often.
    pub fn known_at(&self, param: Param, t: f64) -> Option<f64> {
        let pause = self.usual_pause(param).min(HISTORY_SECONDS as f64);
        self.between(param, t - pause, t).iter().rev().copied().find(|v| !v.is_nan())
    }

    /// Longest pause between two values that is nothing unusual, in seconds.
    pub fn usual_pause(&self, param: Param) -> f64 {
        self.fresh[param].max(SHORTEST_GAP) - 1.0
    }

    /// Learns how often each report is sent.
    pub(super) fn expect_reports(&mut self, periods: &Table<Report, u32>) {
        let mut fresh = Table::filled(|| f64::INFINITY);
        let mut every = Table::filled(|| f64::INFINITY);
        for report in Report::all().filter(|report| periods[*report] > 0) {
            let Contents::Values { slots, .. } = report.contents else { continue };
            let seconds = (FRESH_PERIODS * f64::from(periods[report])).max(FRESH);
            let period = f64::from(periods[report]);
            slots.iter().for_each(|slot| {
                fresh[slot.param] = fresh[slot.param].min(seconds);
                every[slot.param] = every[slot.param].min(period);
            });
        }
        // Worked out every second, as long as there is something to work with.
        for param in Param::all().filter(|param| param.formula.is_some()) {
            (fresh[param], every[param]) = (FRESH, 1.0);
        }
        (self.fresh, self.every) = (fresh, every);
    }

    /// The last value that arrived after a moment. For checks, which must not
    /// take an old value for the answer to a command.
    pub fn newer_than(&self, param: Param, t: f64) -> Option<f64> {
        self.newest[param].filter(|(arrived, _)| *arrived > t).map(|(_, value)| value)
    }

    /// The last value that was received, and in which second, however old it is.
    pub fn last_received(&self, param: Param) -> Option<(f64, f64)> {
        self.newest[param].map(|(t, value)| (t.floor(), value))
    }

    /// Values from `t` to now, one per second. Seconds without a value are not
    /// a number.
    pub fn since(&self, param: Param, t: f64) -> &[f64] {
        let from = (t - self.first_t).max(0.0) as usize;
        self.values[param].get(from..).unwrap_or_default()
    }

    /// Values between two moments, one per second.
    pub fn between(&self, param: Param, from: f64, to: f64) -> &[f64] {
        let (from, to) = (from.max(self.first_t).floor(), to.floor());
        let values = self.since(param, from);
        let count = (to - from).max(-1.0) as usize + 1;
        values.get(..count).unwrap_or(values)
    }

    /// The true lowest and highest value between two moments, also where several arrived
    /// within a second, and when that was.
    pub fn extremes(&self, param: Param, from: f64, to: f64) -> Option<[(f64, f64); 2]> {
        let from = from.max(self.first_t).floor();
        let values = self.between(param, from, to);
        let seconds = values.iter().enumerate().filter(|(_, v)| !v.is_nan()).map(|(i, v)| (from + i as f64, *v, *v));
        let peaks = &self.peaks[param];
        let (begin, end) =
            (peaks.partition_point(|peak| peak.t < from), peaks.partition_point(|peak| peak.t <= to.floor()));
        let several = peaks.range(begin.min(end)..end).map(|peak| (peak.t, peak.low, peak.high));
        seconds.chain(several).fold(None, |found, (t, low, high)| {
            let [lowest, highest] = found.unwrap_or([(t, low), (t, high)]);
            Some([if low < lowest.1 { (t, low) } else { lowest }, if high > highest.1 { (t, high) } else { highest }])
        })
    }

    /// The lowest and the highest of each second that had several values.
    pub fn within_seconds(&self, param: Param, from: f64, to: f64) -> impl Iterator<Item = (f64, f64)> {
        let peaks = self.peaks[param].iter().skip_while(move |peak| peak.t < from);
        peaks.take_while(move |peak| peak.t <= to).map(|peak| (peak.low, peak.high))
    }

    /// The true lowest and highest value between two moments.
    pub fn range(&self, param: Param, from: f64, to: f64) -> Option<(f64, f64)> {
        self.extremes(param, from, to).map(|[(_, low), (_, high)]| (low, high))
    }

    /// The value in one second. Not a number if there is none.
    pub fn at(&self, param: Param, t: f64) -> f64 {
        self.position(t).and_then(|at| self.values[param].get(at)).map_or(f64::NAN, |v| *v)
    }

    /// Packets of an app in `seconds` seconds from `t` on.
    pub fn packets(&self, app: App, t: f64, seconds: usize) -> PacketTotals {
        let from = (t - self.first_t).floor();
        // A range that begins before the record is cut, not moved.
        let skipped = (-from).max(0.0) as usize;
        let counts = self.counts[app].iter().skip(from.max(0.0) as usize);
        counts.take(seconds.saturating_sub(skipped)).fold(PacketTotals::default(), PacketTotals::add)
    }

    /// Packets of an app in the last `seconds` seconds.
    pub fn recent_packets(&self, app: App, seconds: usize) -> PacketTotals {
        self.counts[app].iter().rev().take(seconds).fold(PacketTotals::default(), PacketTotals::add)
    }
}

/// Packets over a longer time.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct PacketTotals {
    pub received: u32,
    pub damaged: u32,
    pub lost: u32,
}

impl PacketTotals {
    fn add(self, counts: &PacketCounts) -> Self {
        PacketTotals {
            received: self.received + u32::from(counts.received),
            damaged: self.damaged + u32::from(counts.damaged),
            lost: self.lost + u32::from(counts.lost),
        }
    }

    pub fn plus(self, other: Self) -> Self {
        PacketTotals {
            received: self.received + other.received,
            damaged: self.damaged + other.damaged,
            lost: self.lost + other.lost,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mission::demo::{apps, params};

    const T: f64 = 1_000_000.0;

    #[test]
    fn the_record_is_bounded_and_stays_aligned() {
        let mut history = History::new(T);
        for i in 0..HISTORY_SECONDS * 2 {
            history.store(params::BUS_V, T + i as f64 + 0.4, i as f64);
            history.open_second();
        }
        let kept = history.since(params::BUS_V, 0.0).len();
        assert!((HISTORY_SECONDS..=HISTORY_SECONDS + HISTORY_CUT).contains(&kept), "{kept}");
        assert_eq!(history.last_t(), T + 2.0 * HISTORY_SECONDS as f64);
        assert_eq!(history.last_received(params::BUS_V).unwrap().0, history.last_t() - 1.0);
        assert_eq!(history.since(params::BUS_V, history.last_t() - 10.0)[0] as usize, HISTORY_SECONDS * 2 - 10);
    }

    #[test]
    fn a_short_peak_between_two_seconds_is_kept() {
        let mut history = History::new(T);
        for (t, value) in [(0.0, 10.0), (0.1, 99.0), (0.2, 11.0), (0.3, 11.0)] {
            history.store(params::BUS_V, T + t, value);
        }
        (0..5).for_each(|_| history.open_second());
        history.store(params::BUS_V, T + 4.0, 3_000_002_131.0);
        assert_eq!(history.extremes(params::BUS_V, T, T + 2.0), Some([(T, 10.0), (T, 99.0)]));
        assert_eq!(history.extremes(params::BUS_V, T + 1.0, T + 3.0), None);
        // The average of its second, and with all its digits.
        assert_eq!((history.at(params::BUS_V, T), history.at(params::BUS_V, T + 4.0)), (32.75, 3_000_002_131.0));
        history.store(params::BUS_V, T + 5.0, f64::INFINITY);
        assert_eq!(history.latest(params::BUS_V), f64::INFINITY);
        assert_eq!(history.extremes(params::BUS_V, T + 5.0, T + 5.0), None);
    }

    #[test]
    fn old_values_are_not_shown_as_current() {
        let mut history = History::new(T);
        history.store(params::BUS_V, T, 28.0);
        (0..2).for_each(|_| history.open_second());
        assert_eq!(history.latest(params::BUS_V), 28.0);
        history.open_second();
        assert!(history.latest(params::BUS_V).is_nan());
        assert_eq!(history.last_received(params::BUS_V), Some((T, 28.0)));
    }

    #[test]
    fn skipped_time_stays_empty() {
        let mut history = History::new(T);
        history.count_received(Some(apps::PCU), T, false);
        history.skip_to(T + 500.0);
        assert_eq!((history.first_t(), history.last_t()), (T, T + 500.0));
        assert_eq!(history.packets(apps::PCU, T - 5.0, 6).received, 1);
        assert_eq!(history.packets(apps::PCU, T - 5.0, 5).received, 0);
        history.skip_to(T + 1e6);
        assert_eq!((history.first_t(), history.last_t()), (T + 1e6, T + 1e6));
    }
}
