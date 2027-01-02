//! Which telemetry packets are missing, by their sequence counts.

use std::collections::BTreeMap;

use firstbeep_core::mission::packets;
use firstbeep_core::proto::packet::{IDLE_APID, is_late, next_count, skipped};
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
#[derive(Clone, Copy, Default)]
struct Counts {
    last: Option<u16>,
    missing: u64,
    jumps: u64,
    late: u64,
}

impl PacketCounts {
    pub fn add(&mut self, packet: &[u8]) {
        let header = PrimaryHeader::read(packet).filter(|h| h.length == packet.len());
        let Some(header) = header.filter(|h| h.direction == Direction::Telemetry) else {
            self.unreadable += 1;
            return;
        };
        self.telemetry += 1;
        if packets().read(packet).is_ok_and(|reading| reading.integrity == Integrity::Wrong) {
            self.damaged += 1;
            // Its count can be damaged as well, and is believed only if it is the next one.
            let last = self.counts.get(&header.apid).and_then(|counts| counts.last);
            if last.map(next_count) != Some(header.count) {
                return;
            }
        }
        // Fills up frames, and has no count that would mean anything.
        if header.apid == IDLE_APID {
            return;
        }
        let counts = self.counts.entry(header.apid).or_default();
        match counts.last.map(|last| skipped(last, header.count)) {
            Some(Some(missing)) => counts.missing += u64::from(missing),
            Some(None) if counts.last.is_some_and(|last| is_late(last, header.count)) => counts.late += 1,
            Some(None) => counts.jumps += 1,
            None => {}
        }
        // One that was overtaken on its way does not turn the count back.
        if counts.last.is_none_or(|last| !is_late(last, header.count)) {
            counts.last = Some(header.count);
        }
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
            let before = before.counts.get(apid).copied().unwrap_or_default();
            let missing = now.missing.saturating_sub(before.missing);
            let late = now.late.saturating_sub(before.late);
            let jumps = now.jumps.saturating_sub(before.jumps);
            if missing > 0 {
                problems.push(format!("APID 0x{apid:03X}: {} missing, by the sequence count", many(missing, "packet")));
            }
            if late > 0 {
                problems.push(format!(
                    "APID 0x{apid:03X}: {} came late or twice. Late ones are among the missing",
                    many(late, "packet")
                ));
            }
            if jumps > 0 {
                problems.push(format!(
                    "APID 0x{apid:03X}: the sequence count jumped {}. The app has probably restarted",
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
