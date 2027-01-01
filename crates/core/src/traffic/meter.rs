use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};

use firstbeep_proto::packet::{PRIMARY_LEN, PrimaryHeader};
use firstbeep_proto::{Direction, Integrity, MessageKey, MessageKind, Part, PartSizes, Reading};

use super::ring::{Amount, Ring};
use crate::limits::TRAFFIC_MESSAGES;
use crate::mission::messages::{command_key, describe, foreign_name, is_foreign, report_of};
use crate::mission::{App, Command, Report, packets};

/// An hour. That takes 43 kB for each message.
pub(super) const SECONDS_KEPT: usize = 3600;
pub(super) const MINUTES_KEPT: usize = 24 * 60;

/// What is counted together.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub enum Stream {
    Message(MessageKey),
    /// Failed their checksum. Their header may be wrong too, so they are not
    /// put down to a message.
    Damaged(Direction),
    /// Of an app with this APID, which the mission file does not have. Nothing is
    /// known about what is in it, so it cannot be called damaged either.
    Foreign(Direction, u16),
    /// Not a packet of the standard in use.
    Unreadable,
    /// More kinds of messages than can be counted apart.
    Other(Direction),
}

impl Stream {
    pub fn direction(self) -> Direction {
        match self {
            Stream::Message(key) => key.direction,
            Stream::Damaged(direction) | Stream::Other(direction) | Stream::Foreign(direction, _) => direction,
            Stream::Unreadable => Direction::Telemetry,
        }
    }

    /// What it is called in the packet standard.
    pub fn label(self) -> String {
        match self {
            Stream::Message(key) => packets().label(&key),
            Stream::Damaged(_) => "Wrong checksum".into(),
            Stream::Foreign(..) => "Not in mission file".into(),
            Stream::Unreadable => "Not readable".into(),
            Stream::Other(_) => "All others".into(),
        }
    }
}

/// Everything counted about one message.
#[derive(Clone)]
pub struct MessageTraffic {
    pub stream: Stream,
    pub app: Option<App>,
    /// For people, such as `Housekeeping report 1`.
    pub name: String,
    pub kind: MessageKind,
    pub packets: u64,
    pub bytes: u64,
    /// Bytes by purpose, over the whole session.
    parts: [u64; Part::ALL.len()],
    pub first_t: f64,
    pub last_t: f64,
    /// Packets with the same values as the one before.
    pub repeats: u64,
    last_values: u64,
    seconds: Ring,
    minutes: Ring,
}

impl MessageTraffic {
    fn new(stream: Stream, app: Option<App>, name: String, kind: MessageKind, t: f64) -> Self {
        MessageTraffic {
            stream,
            app,
            name,
            kind,
            packets: 0,
            bytes: 0,
            parts: [0; Part::ALL.len()],
            first_t: t,
            last_t: t,
            repeats: 0,
            last_values: 0,
            seconds: Ring::new(SECONDS_KEPT),
            minutes: Ring::new(MINUTES_KEPT),
        }
    }

    fn add(&mut self, t: f64, sizes: &PartSizes, values: &[u8]) {
        let (bytes, overhead) = (sizes.total(), sizes.overhead());
        let mut hasher = DefaultHasher::new();
        values.hash(&mut hasher);
        let values = hasher.finish();
        if self.packets > 0 && values == self.last_values {
            self.repeats += 1;
        }
        self.last_values = values;
        self.packets += 1;
        self.bytes += u64::from(bytes);
        self.parts.iter_mut().zip(Part::ALL).for_each(|(sum, part)| *sum += u64::from(sizes.get(part)));
        self.last_t = t;
        self.seconds.add(t as u64, bytes, overhead);
        self.minutes.add(t as u64 / 60, bytes, overhead);
    }

    /// Average bytes of a packet for one purpose.
    pub fn part(&self, part: Part) -> f64 {
        let sum = self.parts.iter().zip(Part::ALL).find(|(_, p)| *p == part).map_or(0, |(sum, _)| *sum);
        sum as f64 / self.packets.max(1) as f64
    }

    pub fn packet_size(&self) -> f64 {
        self.bytes as f64 / self.packets.max(1) as f64
    }

    /// Share of bytes that are not values, from 0 to 1.
    pub fn overhead_share(&self) -> f64 {
        1.0 - self.part(Part::Values) / self.packet_size().max(1.0)
    }

    pub fn report(&self) -> Option<Report> {
        match self.stream {
            Stream::Message(key) => report_of(&key),
            _ => None,
        }
    }

    pub(super) fn in_second(&self, second: u64) -> Amount {
        self.seconds.get(second)
    }

    pub(super) fn in_minute(&self, minute: u64) -> Amount {
        self.minutes.get(minute)
    }
}

/// Counts the packets on the link by message.
pub struct TrafficMeter {
    start: f64,
    messages: Vec<MessageTraffic>,
    places: HashMap<Stream, usize>,
}

impl TrafficMeter {
    pub(crate) fn new(start: f64) -> Self {
        TrafficMeter { start, messages: vec![], places: HashMap::new() }
    }

    /// When counting began.
    pub fn start(&self) -> f64 {
        self.start
    }

    pub fn messages(&self) -> impl Iterator<Item = &MessageTraffic> {
        self.messages.iter()
    }

    pub fn get(&self, stream: Stream) -> Option<&MessageTraffic> {
        self.messages.get(*self.places.get(&stream)?)
    }

    /// Counts one packet.
    pub(crate) fn count(&mut self, t: f64, app: Option<App>, packet: &[u8], reading: &Reading) {
        if reading.integrity == Integrity::Wrong && self.count_foreign(t, packet) {
            return;
        }
        let direction = reading.header.direction;
        let stream = match reading.integrity {
            // Damaged commands were sent like that on purpose.
            Integrity::Wrong if direction == Direction::Telemetry => Stream::Damaged(direction),
            _ => Stream::Message(reading.key),
        };
        let values = packet.get(reading.data.clone()).unwrap_or_default();
        let app = app.filter(|_| matches!(stream, Stream::Message(_)));
        let name = || match stream {
            Stream::Damaged(_) => "Damaged packets".into(),
            _ => name_of(packet, reading),
        };
        let place = self.place(stream, app, name, reading.kind, t);
        if let Some(message) = self.messages.get_mut(place) {
            // Several apps can share a message, such as the events of cFS.
            if message.app != app {
                message.app = None;
            }
            message.add(t, &reading.sizes, values);
        }
    }

    pub(crate) fn count_unreadable(&mut self, t: f64, bytes: &[u8]) {
        if self.count_foreign(t, bytes) {
            return;
        }
        let name = || "Unreadable bytes".into();
        let place = self.place(Stream::Unreadable, None, name, MessageKind::Other, t);
        if let Some(message) = self.messages.get_mut(place) {
            message.add(t, &PartSizes { padding: bytes.len() as u32, ..Default::default() }, &[]);
        }
    }

    /// Counts a packet of an app that the mission file does not have. Returns
    /// whether it is one.
    fn count_foreign(&mut self, t: f64, packet: &[u8]) -> bool {
        let Some(header) = PrimaryHeader::read(packet).filter(|_| is_foreign(packet)) else { return false };
        let name = || foreign_name(header.apid);
        let place = self.place(Stream::Foreign(header.direction, header.apid), None, name, MessageKind::Other, t);
        let contents = packet.get(PRIMARY_LEN..).unwrap_or_default();
        if let Some(message) = self.messages.get_mut(place) {
            let sizes = PartSizes { primary: PRIMARY_LEN as u32, values: contents.len() as u32, ..Default::default() };
            message.add(t, &sizes, contents);
        }
        true
    }

    fn place(
        &mut self,
        stream: Stream,
        app: Option<App>,
        name: impl Fn() -> String,
        kind: MessageKind,
        t: f64,
    ) -> usize {
        if let Some(place) = self.places.get(&stream) {
            return *place;
        }
        let is_full = self.messages.len() >= TRAFFIC_MESSAGES;
        let (stream, app, name, kind) = if is_full && matches!(stream, Stream::Message(_) | Stream::Foreign(..)) {
            (Stream::Other(stream.direction()), None, "Other messages".into(), MessageKind::Other)
        } else {
            (stream, app, name(), kind)
        };
        let messages = &mut self.messages;
        *self.places.entry(stream).or_insert_with(|| {
            messages.push(MessageTraffic::new(stream, app, name, kind, t));
            messages.len() - 1
        })
    }
}

fn name_of(packet: &[u8], reading: &Reading) -> String {
    match reading.kind {
        MessageKind::Command => {
            let command = Command::offered().find(|c| command_key(*c) == reading.key);
            command.map_or("Unknown command".into(), |c| c.path())
        }
        // Without the number that is in this packet only.
        MessageKind::Other => describe(packet, reading).split(',').next().unwrap_or_default().to_string(),
        _ => describe(packet, reading),
    }
}
