//! The CCSDS space packet: a six-byte primary header, then data.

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

/// A packet with a count this far back was overtaken by others on its way.
/// Further back means that the sender has started again.
const OVERTAKEN: u16 = 4;

/// Whether a packet comes late, or a second time.
pub fn is_late(last: u16, now: u16) -> bool {
    last.wrapping_sub(now) & MAX_COUNT < OVERTAKEN
}

/// More missing packets than this at once, up to a count below it, mean that the
/// sender has restarted.
const JUMP: u16 = 1000;

/// How many packets are missing between two received counts. None if the
/// counter jumped, which says nothing about missing packets: the sender has
/// restarted, or packets came in another order.
pub fn skipped(last: u16, now: u16) -> Option<u16> {
    let number = now.wrapping_sub(last).wrapping_sub(1) & MAX_COUNT;
    // After a restart a count begins near zero again. A large jump that ends elsewhere is
    // a long loss.
    (now != last && (number < JUMP || now >= JUMP)).then_some(number)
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

/// The packets in a datagram: usually one, but a sender may put several into it.
/// What does not look like a packet comes last, as it is.
pub fn split(datagram: &[u8]) -> impl Iterator<Item = &[u8]> {
    let mut rest = datagram;
    std::iter::from_fn(move || {
        if rest.is_empty() {
            return None;
        }
        let length = PrimaryHeader::read(rest).map_or(rest.len(), |header| header.length);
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
        assert!(is_late(7, 7) && is_late(7, 5) && is_late(1, MAX_COUNT) && !is_late(9, 5));
        assert!(!is_late(7, 8) && !is_late(500, 0) && !is_late(7, 100));
        // Restarted, doubled, and in the wrong order.
        assert!([(500, 0), (7, 7), (7, 6)].iter().all(|(last, now)| skipped(*last, *now).is_none()));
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
