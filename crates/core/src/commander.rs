//! Builds command packets for all screens, so that each gets a sequence count
//! of its own.

use crate::language::parse;
use crate::wire::{RawPacket, encode_for_link};
use firstbeep_proto::packet::{MAX_COUNT, next_count};
use firstbeep_proto::{Direction, PrimaryHeader};

pub struct Commander {
    next: u16,
}

impl Default for Commander {
    fn default() -> Self {
        Commander::new()
    }
}

impl Commander {
    pub fn new() -> Commander {
        Commander { next: 0 }
    }

    /// Goes on after a command that was sent earlier, also before a restart.
    pub fn follow(&mut self, packet: &[u8]) {
        if let Some(header) = PrimaryHeader::read(packet).filter(|h| h.direction == Direction::Command) {
            self.next = next_count(header.count);
        }
    }

    /// The packet for a command line, or what is wrong with it.
    pub fn build(&mut self, line: &str, now: f64) -> Result<Vec<u8>, String> {
        let request = parse(line)?;
        let packet = encode_for_link(&request, self.next, now)?;
        // A time-tagged command has a packet around it with a count of its own.
        let used = if request.at.is_some() { 2 } else { 1 };
        self.next = self.next.wrapping_add(used) & MAX_COUNT;
        Ok(packet)
    }

    /// A packet that is sent as it is. Only commands are.
    pub fn check(&self, bytes: Vec<u8>) -> Result<Vec<u8>, String> {
        let raw = RawPacket::from_bytes(bytes)?;
        if raw.sendable() { Ok(raw.bytes) } else { Err("This is not a command of the mission".into()) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: f64 = 1_798_621_200.0;

    fn count(packet: &[u8]) -> u16 {
        PrimaryHeader::read(packet).unwrap().count
    }

    #[test]
    fn every_packet_has_a_count_of_its_own() {
        let mut commander = Commander::new();
        let first = commander.build("EPS.PING", NOW).unwrap();
        assert_eq!(count(&first), 0);
        // 1 for the command itself, 2 for the packet around it.
        assert_eq!(count(&commander.build("EPS.PING at=+10m", NOW).unwrap()), 2);
        assert_eq!(count(&commander.build("OBC.PING", NOW).unwrap()), 3);
        assert!(commander.build("EPS.NOTHING", NOW).is_err());
        assert!(commander.build("EPS.PING at=+1s", NOW).is_err());
        assert_eq!(count(&commander.build("OBC.PING", NOW).unwrap()), 4);
    }

    #[test]
    fn counts_go_on_after_a_restart_and_start_again_at_the_end() {
        let mut commander = Commander::new();
        commander.follow(&[0x19, 0x01, 0xFF, 0xFE, 0, 0]);
        assert_eq!(count(&commander.build("EPS.PING", NOW).unwrap()), 0x3FFF);
        assert_eq!(count(&commander.build("EPS.PING", NOW).unwrap()), 0);
    }

    #[test]
    fn telemetry_is_not_sent() {
        let commander = Commander::new();
        assert!(commander.check(vec![0x09, 0x01, 0xC0, 0, 0, 1, 0, 0]).is_err());
        assert!(commander.check(vec![1, 2]).is_err());
    }
}
