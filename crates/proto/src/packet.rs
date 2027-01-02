//! The CCSDS space packet: a six-byte primary header, then data.

use std::collections::VecDeque;
use std::hash::{DefaultHasher, Hash, Hasher};

/// Length of the primary header in bytes.
pub const PRIMARY_LEN: usize = 6;
pub const MAX_APID: u16 = 0x7FF;
/// Sequence counts have 14 bits and start again after this.
pub const MAX_COUNT: u16 = 0x3FFF;
/// APID of packets that only fill up a frame.
pub const IDLE_APID: u16 = 0x7FF;

#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub enum Direction {
    /// From the spacecraft.
    Telemetry,
    /// To the spacecraft.
    Command,
}

/// Which message a packet carries. Packets with the same key have the same
/// layout, so traffic is counted per key.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub struct MessageKey {
    pub direction: Direction,
    pub apid: u16,
    /// PUS: service and subtype. cFS: function code. F´: opcode or ID.
    pub code: u32,
    /// What the code alone does not tell: a report structure, event or
    /// function ID.
    pub item: Option<u32>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct PrimaryHeader {
    pub version: u8,
    pub direction: Direction,
    /// A secondary header follows.
    pub secondary: bool,
    pub apid: u16,
    pub count: u16,
    /// Length of the whole packet, as the header states it.
    pub length: usize,
}

impl PrimaryHeader {
    /// Reads the header. It can be read from any six bytes, right or wrong.
    pub fn read(packet: &[u8]) -> Option<PrimaryHeader> {
        let (id, sequence, length) = (u16_at(packet, 0)?, u16_at(packet, 2)?, u16_at(packet, 4)?);
        Some(PrimaryHeader {
            version: (id >> 13) as u8,
            direction: if id & 0x1000 != 0 { Direction::Command } else { Direction::Telemetry },
            secondary: id & 0x0800 != 0,
            apid: id & MAX_APID,
            count: sequence & MAX_COUNT,
            // The field counts the bytes after this header, less one.
            length: usize::from(length) + PRIMARY_LEN + 1,
        })
    }

    /// The six bytes of an unsegmented packet.
    pub fn bytes(&self) -> [u8; PRIMARY_LEN] {
        let kind = match self.direction {
            Direction::Command => 0x1000,
            Direction::Telemetry => 0,
        };
        let id = u16::from(self.version & 7) << 13 | kind | u16::from(self.secondary) << 11 | self.apid & MAX_APID;
        let sequence = 0xC000 | self.count & MAX_COUNT;
        let length = self.length.saturating_sub(PRIMARY_LEN + 1).min(usize::from(u16::MAX)) as u16;
        let ([a, b], [c, d], [e, f]) = (id.to_be_bytes(), sequence.to_be_bytes(), length.to_be_bytes());
        [a, b, c, d, e, f]
    }
}

/// The count that follows `count`.
pub fn next_count(count: u16) -> u16 {
    count.wrapping_add(1) & MAX_COUNT
}

/// A packet with a count this far back can have been overtaken by others on its way.
const OVERTAKEN: u16 = 512;
/// So many that follow each other from further back mean that the sender has started again.
const STARTED_AGAIN: u8 = 3;

fn is_behind(last: u16, now: u16) -> bool {
    last.wrapping_sub(now) & MAX_COUNT < OVERTAKEN
}

/// Whether a packet came in its turn.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Turn {
    /// The next one, after so many that are missing. None if the count says nothing about
    /// them: it is the first, the sender has started again, or it does not count.
    Usual { missing: Option<u16> },
    /// Others overtook it, so its values are old.
    Late,
    /// It was here already. Networks sometimes deliver a datagram twice.
    Again,
}

/// Follows the sequence counts of one sender.
#[derive(Clone, Default, Debug)]
pub struct Sequence {
    last: Option<(u16, Option<f64>)>,
    /// The newest packets, each with a fingerprint: some senders never count, and then only
    /// the contents differ.
    seen: VecDeque<(u16, u64)>,
    /// The last one that came late, and how many followed each other up to it.
    late: (u16, u8),
}

impl Sequence {
    /// Takes a good packet. `time` is when it was made on board.
    pub fn take(&mut self, count: u16, packet: &[u8], time: Option<f64>) -> Turn {
        let mut hasher = DefaultHasher::new();
        packet.hash(&mut hasher);
        let print = hasher.finish();
        if self.seen.contains(&(count, print)) {
            return Turn::Again;
        }
        if self.seen.len() >= usize::from(OVERTAKEN) {
            self.seen.pop_front();
        }
        self.seen.push_back((count, print));
        let Some((last, last_time)) = self.last else {
            self.last = Some((count, time));
            return Turn::Usual { missing: None };
        };
        if last != count && is_behind(last, count) {
            // One that was made later than the last was not overtaken: the sender has
            // started to count again. Without a clock to rely on, several have to say so.
            let is_newer = time.zip(last_time).is_some_and(|(now, last)| now > last);
            let in_a_row = if self.late.0 == last_count(count) { self.late.1.saturating_add(1) } else { 1 };
            self.late = (count, in_a_row);
            if !is_newer && in_a_row < STARTED_AGAIN {
                return Turn::Late;
            }
        }
        self.late = (0, 0);
        self.last = Some((count, time));
        Turn::Usual { missing: skipped(last, count) }
    }

    /// Takes one that is damaged. Its count can be damaged as well, and is believed only if
    /// it is the next one.
    pub fn take_damaged(&mut self, count: u16) -> bool {
        match &mut self.last {
            Some((last, _)) if next_count(*last) == count => {
                *last = count;
                true
            }
            _ => false,
        }
    }
}

fn last_count(count: u16) -> u16 {
    count.wrapping_sub(1) & MAX_COUNT
}

/// More missing packets than this at once, up to a count below it, mean that the
/// sender has restarted.
const JUMP: u16 = 1000;

/// How many packets are missing between two received counts. None if the
/// counter jumped, which says nothing about missing packets: the sender has
/// restarted, or packets came in another order.
fn skipped(last: u16, now: u16) -> Option<u16> {
    let number = now.wrapping_sub(last).wrapping_sub(1) & MAX_COUNT;
    // After a restart a count begins near zero again. A large jump that ends elsewhere is
    // a long loss.
    let is_known = !is_behind(last, now) && (number < JUMP || now >= JUMP);
    is_known.then_some(number)
}

// Checked reads. `None` means the packet ends too early.

fn array<const N: usize>(bytes: &[u8], at: usize) -> Option<[u8; N]> {
    bytes.get(at..)?.first_chunk::<N>().copied()
}

pub fn u16_at(bytes: &[u8], at: usize) -> Option<u16> {
    array(bytes, at).map(u16::from_be_bytes)
}

pub fn u32_at(bytes: &[u8], at: usize) -> Option<u32> {
    array(bytes, at).map(u32::from_be_bytes)
}

pub fn f32_at(bytes: &[u8], at: usize) -> Option<f32> {
    array(bytes, at).map(f32::from_be_bytes)
}

/// UDP cannot carry more.
const LONGEST_DATAGRAM: usize = 65_535;

/// The packets in a datagram: usually one, but a sender may put several into it.
/// What does not look like a packet comes last, as it is.
pub fn split(datagram: &[u8]) -> impl Iterator<Item = &[u8]> {
    let mut rest = datagram;
    std::iter::from_fn(move || {
        if rest.is_empty() {
            return None;
        }
        // Only a damaged recording has longer ones. They would fall into millions of pieces.
        let header = PrimaryHeader::read(rest).filter(|_| datagram.len() <= LONGEST_DATAGRAM);
        let length = header.map_or(rest.len(), |header| header.length);
        let (packet, after) = rest.split_at_checked(length).unwrap_or((rest, &[]));
        rest = after;
        Some(packet)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_header_reads_back_as_it_was_written() {
        for direction in [Direction::Telemetry, Direction::Command] {
            let header =
                PrimaryHeader { version: 0, direction, secondary: true, apid: 0x123, count: 0x3FFE, length: 48 };
            assert_eq!(PrimaryHeader::read(&header.bytes()), Some(header));
        }
        assert_eq!(PrimaryHeader::read(&[0; 5]), None);
    }

    #[test]
    fn counts_wrap_around() {
        assert_eq!(next_count(MAX_COUNT), 0);
        let cases = [(7, 8, Some(0)), (7, 10, Some(2)), (MAX_COUNT, 0, Some(0)), (MAX_COUNT - 1, 1, Some(2))];
        assert!(cases.iter().all(|(last, now, expected)| skipped(*last, *now) == *expected));
        let turns = |counts: &[u16]| {
            let mut sequence = Sequence::default();
            // The contents differ where the count is the same.
            counts.iter().enumerate().map(|(i, n)| sequence.take(*n, &[i as u8], None)).collect::<Vec<_>>()
        };
        let next = Turn::Usual { missing: Some(0) };
        let new = Turn::Usual { missing: None };
        assert_eq!(turns(&[7, 8, 10, 9, 11]), [new, next, Turn::Usual { missing: Some(1) }, Turn::Late, next]);
        // Far back, and across the end of the 14 bits.
        assert_eq!(turns(&[300, 40, 301]), [new, Turn::Late, next]);
        assert_eq!(turns(&[MAX_COUNT, 0, MAX_COUNT, 1]), [new, next, Turn::Late, next]);
        // Started again: three in a row say so, or one from so far back that nothing overtook it.
        assert_eq!(turns(&[300, 0, 1, 2, 3]), [new, Turn::Late, Turn::Late, new, next]);
        assert_eq!(turns(&[5_000, 0, 1]), [new, new, next]);
        assert_eq!(turns(&[0, 0, 0]), [new, new, new]);
        // With a clock on board, the first one says so already.
        let mut sequence = Sequence::default();
        sequence.take(300, &[0], Some(50.0));
        assert_eq!(sequence.take(0, &[1], Some(60.0)), new);
        assert_eq!(sequence.take(0, &[1], Some(60.0)), Turn::Again);
        assert_eq!(sequence.take(1, &[2], Some(61.0)), next);
    }

    #[test]
    fn a_datagram_can_hold_several_packets() {
        let packet = |length: u16| {
            let mut bytes = vec![0x08, 0x01, 0xC0, 0x00];
            bytes.extend((length - 1).to_be_bytes());
            bytes.extend(vec![0xAA; length.into()]);
            bytes
        };
        let (a, b) = (packet(5), packet(2));
        let both = [a.clone(), b.clone()].concat();
        assert_eq!(split(&both).collect::<Vec<_>>(), [&a, &b]);
        // Cut off, too short, and nothing at all.
        assert_eq!(split(&both[..14]).collect::<Vec<_>>(), [&a[..], &both[11..14]]);
        assert_eq!(split(&[1, 2]).collect::<Vec<_>>(), [&[1, 2]]);
        assert_eq!(split(&[]).count(), 0);
    }
}
