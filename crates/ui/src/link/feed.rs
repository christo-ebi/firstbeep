//! What has arrived, for the session on the screen and for the whole one.
//!
//! After joining, there is often much to catch up with, and a slow connection
//! takes long for it. Live values must not wait for that. So the whole session is
//! put together in the background, from older parts that are asked for one after
//! the other, while the screen shows a short one that begins just now.

use std::collections::VecDeque;

use firstbeep_core::proto::packet::split;
use firstbeep_core::source::{Crossing, Received};
use firstbeep_link::record::seconds;
use firstbeep_link::web::{FromScreen, MOST_IN_A_PART, MOST_RECORDS};
use firstbeep_link::{Record, RecordKind};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Which {
    Whole,
    Short,
}

/// Records that are missing between the older and the live ones.
struct Gap {
    since: f64,
    /// There was nothing missing up to `begin`, and is not up to `have` by now.
    begin: u64,
    have: u64,
    /// The last one that is missing.
    end: u64,
    /// What came after the gap, to be added once it is closed.
    kept: VecDeque<Received>,
    asked_at: Option<f64>,
}

#[derive(Default)]
pub(super) struct Feed {
    /// Arrived but not worked through yet, in order.
    whole: VecDeque<Received>,
    /// The same for the short session, while there is one.
    short: Option<VecDeque<Received>>,
    /// Number and time of the last record that was pushed.
    pub last: u64,
    pub last_t: f64,
    gap: Option<Gap>,
    /// How many records to ask for at once.
    part: u64,
    /// The short session has to begin anew.
    pub is_new: bool,
}

const FIRST_PART: u64 = 250;
/// Parts are made so large that they take about this long, in seconds. While one
/// is on its way, live data waits behind it.
const QUICK: f64 = 0.12;
const LONG: f64 = 0.4;

impl Feed {
    /// The first connection. A recording is all gap, and has no live end.
    pub fn begin(&mut self, shown_after: u64, pushed_after: u64, is_past: bool, now: f64) {
        self.last = shown_after;
        self.part = FIRST_PART;
        if pushed_after > shown_after {
            self.open_gap(pushed_after, now);
            if is_past {
                (self.short, self.is_new) = (None, false);
            }
        }
    }

    /// Connected again, or some were left out. Pushed records go on after this
    /// number. False if too many are missing to catch up.
    pub fn go_on(&mut self, pushed_after: u64, now: f64) -> bool {
        if pushed_after > self.last {
            self.open_gap(pushed_after, now);
        }
        self.gap.as_ref().is_none_or(|gap| gap.end - gap.have <= MOST_RECORDS + MOST_RECORDS / 4)
    }

    fn open_gap(&mut self, end: u64, now: f64) {
        let last = self.last;
        let gap = self.gap.get_or_insert_with(|| Gap {
            since: now,
            begin: last,
            have: last,
            end,
            kept: VecDeque::new(),
            asked_at: None,
        });
        // What was kept comes again, because it is not next to the rest any more.
        gap.kept.clear();
        gap.end = end;
        (self.short, self.is_new) = (Some(VecDeque::new()), true);
        self.last = end;
    }

    /// What was asked for on another connection will not come.
    pub fn forget_question(&mut self) {
        if let Some(gap) = &mut self.gap {
            gap.asked_at = None;
        }
    }

    /// Takes a record that was pushed.
    pub fn take(&mut self, record: Record) {
        // Sent twice, if it was on its way when the connection broke.
        if record.id <= self.last {
            return;
        }
        (self.last, self.last_t) = (record.id, seconds(record.t));
        if let Some(short) = &mut self.short {
            each(&record, |received| short.push_back(received));
        }
        match &mut self.gap {
            Some(gap) if gap.kept.len() as u64 >= MOST_RECORDS => {
                gap.kept.clear();
                gap.end = record.id;
            }
            Some(gap) => each(&record, |received| gap.kept.push_back(received)),
            None => each(&record, |received| self.whole.push_back(received)),
        }
    }

    /// Asks for the next part, unless one is on its way.
    pub fn ask(&mut self, now: f64) -> Option<FromScreen> {
        let gap = self.gap.as_mut().filter(|gap| gap.asked_at.is_none())?;
        gap.asked_at = Some(now);
        Some(FromScreen::More { after: gap.have, until: gap.end, count: self.part })
    }

    pub fn is_waiting(&self) -> bool {
        self.gap.as_ref().is_some_and(|gap| gap.asked_at.is_some())
    }

    /// Takes the part that was asked for. Returns how long it took.
    pub fn take_older(&mut self, records: Vec<Record>, now: f64) -> Option<f64> {
        let gap = self.gap.as_mut()?;
        let took = gap.asked_at.take().map(|asked| now - asked);
        // None means that the rest is not there.
        let last = records.last().map_or(gap.end, |record| record.id);
        for record in records.iter().filter(|record| record.id > gap.have && record.id <= gap.end) {
            each(record, |received| self.whole.push_back(received));
        }
        gap.have = gap.have.max(last.min(gap.end));
        if gap.have >= gap.end {
            self.whole.append(&mut gap.kept);
            self.gap = None;
        }
        self.part = match took {
            Some(took) if took < QUICK => self.part * 2,
            Some(took) if took > LONG => self.part / 2,
            _ => self.part,
        }
        .clamp(FIRST_PART / 5, MOST_IN_A_PART);
        took
    }

    /// Whether there is nothing between what is there and what is live.
    pub fn is_complete(&self) -> bool {
        self.gap.is_none()
    }

    /// How much of the gap is closed, from 0 to 1, and since when it is open.
    pub fn progress(&self) -> Option<(f64, f64)> {
        let gap = self.gap.as_ref()?;
        Some(((gap.have - gap.begin) as f64 / (gap.end - gap.begin).max(1) as f64, gap.since))
    }

    /// The session that the screen shows.
    pub fn shown(&self) -> Which {
        if self.short.is_some() { Which::Short } else { Which::Whole }
    }

    /// The short session is not needed any more.
    pub fn drop_short(&mut self) {
        self.short = None;
    }

    pub fn queue(&self, which: Which) -> Option<&VecDeque<Received>> {
        match which {
            Which::Whole => Some(&self.whole),
            Which::Short => self.short.as_ref(),
        }
    }

    /// Hands over what happened up to `t`.
    pub fn hand_over(&mut self, which: Which, t: f64) -> Vec<Received> {
        let queue = match which {
            Which::Whole => Some(&mut self.whole),
            Which::Short => self.short.as_mut(),
        };
        queue.map_or_else(Vec::new, |queue| {
            let count = queue.iter().take_while(|record| record.t <= t).count();
            queue.drain(..count).collect()
        })
    }
}

/// What a record holds. Several packets can arrive in one datagram.
fn each(record: &Record, mut take: impl FnMut(Received)) {
    let t = seconds(record.t);
    let what = match record.kind {
        RecordKind::Telemetry => {
            let packets = split(&record.bytes);
            return packets.for_each(|packet| take(Received { t, what: Crossing::Telemetry, bytes: packet.to_vec() }));
        }
        RecordKind::Command => Crossing::Command,
        RecordKind::Note => Crossing::Note,
        RecordKind::Test => Crossing::Test,
        RecordKind::Run => Crossing::Run,
        RecordKind::By => Crossing::By,
    };
    take(Received { t, what, bytes: record.bytes.clone() });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn records(ids: std::ops::RangeInclusive<u64>) -> Vec<Record> {
        let record = |id| Record { id, t: id as i64 * 1_000_000_000, kind: RecordKind::Note, bytes: vec![] };
        ids.map(record).collect()
    }

    /// The seconds of everything in a session, which are its numbers here.
    fn all(feed: &mut Feed, which: Which) -> Vec<u64> {
        feed.hand_over(which, f64::INFINITY).iter().map(|received| received.t as u64).collect()
    }

    /// Closes the gap as a server would that has everything.
    fn fill(feed: &mut Feed) {
        while let Some(FromScreen::More { after, until, count }) = feed.ask(0.0) {
            assert!(feed.is_waiting() && feed.ask(0.0).is_none());
            feed.take_older(records(after + 1..=until.min(after + count)), 0.2);
        }
    }

    #[test]
    fn live_records_are_shown_while_older_ones_are_missing() {
        let mut feed = Feed::default();
        feed.begin(10, 1_000, false, 0.0);
        assert_eq!((feed.shown(), feed.is_new), (Which::Short, true));
        records(1_001..=1_003).into_iter().for_each(|record| feed.take(record));
        assert_eq!(all(&mut feed, Which::Short), [1_001, 1_002, 1_003]);
        assert!(all(&mut feed, Which::Whole).is_empty());
        fill(&mut feed);
        records(1_002..=1_004).into_iter().for_each(|record| feed.take(record));
        assert!(feed.is_complete());
        assert_eq!(all(&mut feed, Which::Whole), (11..=1_004).collect::<Vec<_>>());
    }

    #[test]
    fn a_connection_that_breaks_again_and_again_leaves_nothing_out() {
        let mut feed = Feed::default();
        feed.begin(0, 0, false, 0.0);
        assert_eq!(feed.shown(), Which::Whole);
        records(1..=5).into_iter().for_each(|record| feed.take(record));
        // Few are missing, so they are pushed.
        assert!(feed.go_on(5, 1.0) && feed.is_complete());
        // Many are missing. Halfway through, it happens again.
        assert!(feed.go_on(3_000, 2.0));
        records(3_001..=3_100).into_iter().for_each(|record| feed.take(record));
        feed.ask(3.0);
        feed.take_older(records(6..=255), 3.1);
        feed.ask(4.0);
        feed.forget_question();
        assert!(feed.go_on(9_000, 5.0));
        records(9_001..=9_002).into_iter().for_each(|record| feed.take(record));
        assert_eq!(all(&mut feed, Which::Short), [9_001, 9_002]);
        fill(&mut feed);
        assert_eq!(all(&mut feed, Which::Whole), (1..=9_002).collect::<Vec<_>>());
        assert!(!feed.go_on(900_000, 6.0));
    }

    #[test]
    fn a_recording_is_all_older() {
        let mut feed = Feed::default();
        feed.begin(3, 700, true, 0.0);
        assert_eq!((feed.shown(), feed.is_new), (Which::Whole, false));
        feed.ask(0.0);
        feed.take_older(records(4..=300), 9.0);
        // It took long, so the next part is smaller.
        assert!(matches!(feed.ask(9.0), Some(FromScreen::More { after: 300, until: 700, count: 125 })));
        // The rest was lost.
        feed.take_older(vec![], 9.1);
        assert!(feed.is_complete() && feed.progress().is_none());
        assert_eq!(all(&mut feed, Which::Whole).len(), 297);
    }
}
