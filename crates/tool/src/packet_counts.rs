//! Which telemetry packets are missing, by their sequence counts.

use std::collections::BTreeMap;

use firstbeep_core::mission::messages::is_foreign;
use firstbeep_core::mission::packets;
use firstbeep_core::proto::packet::{IDLE_APID, Sequence, Turn};
use firstbeep_core::proto::{Direction, Integrity, PrimaryHeader};

#[derive(Clone, Default)]
pub struct PacketCounts {
    pub telemetry: u64,
    /// Bytes that are no packet.
    unreadable: u64,
    /// Arrived with a wrong checksum.
    pub damaged: u64,
    counts: BTreeMap<u16, Counts>,
}

/// The sequence counts of an APID.
#[derive(Clone, Default)]
struct Counts {
    sequence: Sequence,
    has_begun: bool,
    missing: u64,
    jumps: u64,
    late: u64,
    again: u64,
}

impl PacketCounts {
    pub fn add(&mut self, packet: &[u8]) {
        let header = PrimaryHeader::read(packet).filter(|h| h.length == packet.len());
        let Some(header) = header.filter(|h| h.direction == Direction::Telemetry) else {
            self.unreadable += 1;
            return;
        };
        self.telemetry += 1;
        // Fills up frames, and has no count that would mean anything.
        if header.apid == IDLE_APID {
            return;
        }
        let reading = packets().read(packet).ok();
        let counts = self.counts.entry(header.apid).or_default();
        // Of an app that is not in the mission file, nobody knows what its checksum is.
        let is_wrong = reading.as_ref().is_some_and(|reading| reading.integrity == Integrity::Wrong);
        if is_wrong && !is_foreign(packet) {
            self.damaged += 1;
            counts.sequence.take_damaged(header.count);
            return;
        }
        match counts.sequence.take(header.count, packet, reading.and_then(|reading| reading.time)) {
            Turn::Usual { missing: Some(missing) } => counts.missing += u64::from(missing),
            Turn::Usual { missing: None } => counts.jumps += u64::from(counts.has_begun),
            // It was counted as missing.
            Turn::Late => (counts.late, counts.missing) = (counts.late + 1, counts.missing.saturating_sub(1)),
            Turn::Again => counts.again += 1,
        }
        counts.has_begun = true;
    }

    /// What has gone wrong since `before`, which is a copy from an earlier moment.
    pub fn problems_since(&self, before: &PacketCounts) -> Vec<String> {
        let mut problems = vec![];
        let unreadable = self.unreadable.saturating_sub(before.unreadable);
        if unreadable > 0 {
            problems.push(format!(
                "{} no packet",
                if unreadable == 1 { "1 datagram is".into() } else { format!("{unreadable} datagrams are") }
            ));
        }
        for (apid, now) in &self.counts {
            let before = before.counts.get(apid).cloned().unwrap_or_default();
            let missing = now.missing.saturating_sub(before.missing);
            let late = now.late.saturating_sub(before.late);
            let jumps = now.jumps.saturating_sub(before.jumps);
            if missing > 0 {
                problems.push(format!("APID 0x{apid:03X}: {} missing, by the sequence count", many(missing, "packet")));
            }
            if late > 0 {
                problems.push(format!("APID 0x{apid:03X}: {} came late", many(late, "packet")));
            }
            let again = now.again.saturating_sub(before.again);
            if again > 0 {
                problems.push(format!("APID 0x{apid:03X}: {} came twice", many(again, "packet")));
            }
            if jumps > 0 {
                problems.push(format!(
                    "APID 0x{apid:03X}: the sequence count began again or stood still {}. The app has probably restarted",
                    many(jumps, "time")
                ));
            }
        }
        problems
    }
}

/// A number with its noun, such as `1 packet` or `3 packets`.
pub fn many(count: u64, noun: &str) -> String {
    format!("{count} {noun}{}", if count == 1 { "" } else { "s" })
}

#[cfg(test)]
mod tests {
    use firstbeep_core::mission::use_standard;
    use firstbeep_core::proto::Standard;

    use super::*;

    #[test]
    fn only_packets_of_known_apps_can_be_damaged() {
        use_standard(Standard::Pus);
        // Long enough for PUS, with a checksum that does not fit.
        let packet = |apid: u16| {
            let mut bytes = PrimaryHeader {
                version: 0,
                direction: Direction::Telemetry,
                secondary: true,
                apid,
                count: 0,
                length: 40,
            }
            .bytes()
            .to_vec();
            bytes.resize(40, 0xA5);
            bytes
        };
        let mut counts = PacketCounts::default();
        // Packets of F´ itself, on the link of a mission whose apps speak PUS.
        counts.add(&packet(0x001));
        assert_eq!((counts.telemetry, counts.damaged), (1, 0));
        counts.add(&packet(0x101));
        assert_eq!((counts.telemetry, counts.damaged), (2, 1));
    }
}
