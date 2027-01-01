use firstbeep_proto::Direction;

use super::meter::{MINUTES_KEPT, MessageTraffic, SECONDS_KEPT, Stream, TrafficMeter};
use super::ring::Amount;
use crate::mission::{App, Subsystem};

/// How far back to look.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Window {
    OneMinute,
    FiveMinutes,
    FifteenMinutes,
    OneHour,
    OneDay,
}

impl Window {
    /// From short to long.
    pub const ALL: [Window; 5] =
        [Window::OneMinute, Window::FiveMinutes, Window::FifteenMinutes, Window::OneHour, Window::OneDay];

    pub fn label(self) -> &'static str {
        match self {
            Window::OneMinute => "1 min",
            Window::FiveMinutes => "5 min",
            Window::FifteenMinutes => "15 min",
            Window::OneHour => "1 hour",
            Window::OneDay => "24 hours",
        }
    }

    pub fn seconds(self) -> u64 {
        match self {
            Window::OneMinute => 60,
            Window::FiveMinutes => 300,
            Window::FifteenMinutes => 900,
            Window::OneHour => 3600,
            Window::OneDay => 86_400,
        }
    }

    /// The next longer or shorter one.
    pub fn next(self, longer: bool) -> Option<Window> {
        let at = Window::ALL.iter().position(|window| *window == self)?;
        let next = if longer { at.checked_add(1) } else { at.checked_sub(1) };
        Window::ALL.get(next?).copied()
    }

    /// How long ago this one can still be shown, in seconds.
    pub fn kept(self) -> f64 {
        (if self.step() == 1 { SECONDS_KEPT } else { MINUTES_KEPT * 60 }) as f64
    }

    /// Short windows are counted by the second, long ones by the minute.
    fn step(self) -> u64 {
        match self {
            Window::OneMinute | Window::FiveMinutes | Window::FifteenMinutes => 1,
            Window::OneHour | Window::OneDay => 60,
        }
    }

    /// Seconds in one bar of the chart. Slow reports are spread over it.
    pub fn bar(self) -> u64 {
        match self {
            Window::OneMinute => 5,
            Window::FiveMinutes => 10,
            Window::FifteenMinutes => 30,
            Window::OneHour => 120,
            Window::OneDay => 1800,
        }
    }
}

/// Traffic during a window.
#[derive(Clone, Copy, PartialEq, Default, Debug)]
pub struct Usage {
    pub packets: u64,
    pub bytes: u64,
    pub overhead: u64,
    /// Seconds that were counted.
    pub seconds: f64,
}

impl Usage {
    fn add(&mut self, amount: Amount) {
        self.packets += u64::from(amount.packets);
        self.bytes += u64::from(amount.bytes);
        self.overhead += u64::from(amount.overhead);
    }

    pub fn plus(self, other: Usage) -> Usage {
        Usage {
            packets: self.packets + other.packets,
            bytes: self.bytes + other.bytes,
            overhead: self.overhead + other.overhead,
            seconds: self.seconds.max(other.seconds),
        }
    }

    /// Bits per second.
    pub fn rate(self) -> f64 {
        self.bytes as f64 * 8.0 / self.seconds.max(1.0)
    }

    pub fn packet_rate(self) -> f64 {
        self.packets as f64 / self.seconds.max(1.0)
    }

    pub fn packet_size(self) -> f64 {
        self.bytes as f64 / self.packets.max(1) as f64
    }

    /// Share of bytes that are not values, from 0 to 1.
    pub fn overhead_share(self) -> f64 {
        self.overhead as f64 / self.bytes.max(1) as f64
    }
}

/// What rows are added up by.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Group {
    Subsystem,
    App,
    Message,
}

/// One line of the traffic table.
#[derive(Clone, PartialEq, Debug)]
pub struct Row {
    pub subsystem: Option<Subsystem>,
    pub app: Option<App>,
    /// Set when the row is a single message.
    pub stream: Option<Stream>,
    pub name: String,
    pub detail: String,
    pub direction: Option<Direction>,
    pub usage: Usage,
    /// Bytes in the whole session.
    pub total: u64,
    pub last_t: f64,
}

/// The traffic of a window, ready to be shown.
#[derive(Clone, Copy)]
pub struct TrafficView<'a> {
    meter: &'a TrafficMeter,
    window: Window,
    now: f64,
}

impl<'a> TrafficView<'a> {
    /// `now` is the second that is still being filled, and is left out. An
    /// earlier time shows the traffic up to then.
    pub fn new(meter: &'a TrafficMeter, window: Window, now: f64) -> Self {
        TrafficView { meter, window, now }
    }

    /// Steps of the window, as first and last number (not included).
    fn steps(&self) -> (u64, u64) {
        let step = self.window.step();
        let end = (self.now as u64).div_ceil(step).max(1);
        let start = end.saturating_sub(self.window.seconds() / step);
        (start.max(self.meter.start() as u64 / step), end)
    }

    fn amount(&self, message: &MessageTraffic, step: u64) -> Amount {
        if self.window.step() == 1 { message.in_second(step) } else { message.in_minute(step) }
    }

    /// Seconds that the window really covers. Less than its length when the
    /// session is younger.
    fn covered(&self) -> f64 {
        let (start, _) = self.steps();
        (self.now - (start as f64 * self.window.step() as f64).max(self.meter.start())).max(1.0)
    }

    pub fn usage(&self, message: &MessageTraffic) -> Usage {
        let (start, end) = self.steps();
        let mut usage = Usage { seconds: self.covered(), ..Default::default() };
        (start..end).for_each(|step| usage.add(self.amount(message, step)));
        usage
    }

    pub fn total(&self, direction: Direction) -> Usage {
        let ours = self.meter.messages().filter(|m| m.stream.direction() == direction);
        ours.map(|m| self.usage(m)).fold(Usage { seconds: self.covered(), ..Default::default() }, Usage::plus)
    }

    /// Highest rate in one step of the window, in bit/s: a second in short
    /// windows and a minute in long ones.
    pub fn peak(&self, direction: Direction) -> f64 {
        let (start, end) = self.steps();
        let ours: Vec<_> = self.meter.messages().filter(|m| m.stream.direction() == direction).collect();
        // The first and last minute may not be whole.
        let whole = if self.window.step() == 1 { start..end } else { start + 1..end.saturating_sub(1) };
        let bytes = |step| ours.iter().map(|m| u64::from(self.amount(m, step).bytes)).sum::<u64>();
        let most = whole.map(bytes).max().unwrap_or(0);
        most as f64 * 8.0 / self.window.step() as f64
    }

    /// Start of each bar of the chart, and its length in seconds. Every bar is
    /// whole, so that the first and last one do not look low.
    pub fn bars(&self) -> (Vec<f64>, f64) {
        let bar = self.window.bar();
        let (start, _) = self.steps();
        let first = (start * self.window.step()).max(self.meter.start().ceil() as u64).div_ceil(bar);
        let last = self.now as u64 / bar;
        ((first..last).map(|i| (i * bar) as f64).collect(), bar as f64)
    }

    /// Average rate of a message in a bar that begins at `t`, in bit/s.
    pub fn bar_rate(&self, message: &MessageTraffic, t: f64) -> f64 {
        let (step, bar) = (self.window.step(), self.window.bar());
        let first = t as u64 / step;
        let bytes: u64 = (first..first + bar / step).map(|s| u64::from(self.amount(message, s).bytes)).sum();
        bytes as f64 * 8.0 / bar as f64
    }

    /// The table, most traffic first. `keep` chooses the messages that count.
    pub fn rows(&self, group: Group, keep: impl Fn(&MessageTraffic) -> bool) -> Vec<Row> {
        let mut rows: Vec<Row> = vec![];
        for message in self.meter.messages().filter(|m| keep(m)) {
            let row = self.message_row(message);
            let row = match group {
                Group::Message => row,
                Group::App => summary_row(row, true),
                Group::Subsystem => summary_row(row, false),
            };
            let same = |other: &&mut Row| {
                group != Group::Message
                    && (other.app, other.subsystem, &other.name) == (row.app, row.subsystem, &row.name)
            };
            match rows.iter_mut().find(same) {
                Some(sum) => {
                    sum.usage = sum.usage.plus(row.usage);
                    sum.total += row.total;
                    sum.last_t = sum.last_t.max(row.last_t);
                    sum.direction = sum.direction.filter(|d| Some(*d) == row.direction);
                }
                None => rows.push(row),
            }
        }
        rows.sort_by(|a, b| b.usage.bytes.cmp(&a.usage.bytes).then(b.total.cmp(&a.total)));
        rows
    }

    fn message_row(&self, message: &MessageTraffic) -> Row {
        Row {
            subsystem: message.app.map(|app| app.subsystem),
            app: message.app,
            stream: Some(message.stream),
            name: message.name.clone(),
            detail: message.stream.label(),
            direction: Some(message.stream.direction()),
            usage: self.usage(message),
            total: message.bytes,
            last_t: message.last_t,
        }
    }
}

/// Turns the row of a message into one for its app or subsystem.
fn summary_row(row: Row, by_app: bool) -> Row {
    let (app, name, detail) = match (row.app, row.subsystem) {
        (Some(app), _) if by_app => (Some(app), app.name.to_string(), app.label()),
        (_, Some(subsystem)) => (None, subsystem.name.to_string(), subsystem.key.to_string()),
        _ => (None, "Several apps, or unknown".into(), String::new()),
    };
    Row { app, name, detail, stream: None, ..row }
}
