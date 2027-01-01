//! Whatever arrives, the decoders answer. They never stop the app, and what
//! they say about the bytes adds up.

#![allow(
    clippy::indexing_slicing,
    clippy::unwrap_used,
    clippy::panic,
    reason = "a test may stop at the first surprise"
)]

use firstbeep_proto::{
    Ack, CommandPacket, Direction, EventReport, Integrity, MessageKey, Severity, Standard, TelemetryPacket,
};
use proptest::prelude::*;

fn check(packet: &[u8]) {
    for standard in Standard::ALL {
        let packets = standard.packets();
        let fields = packets.fields(packet);
        let _ = packets.read_schedule(packet);
        let Ok(reading) = packets.read(packet) else {
            assert!(fields.is_empty());
            continue;
        };
        assert_eq!(reading.sizes.total() as usize, packet.len(), "{standard:?}: every byte has one purpose");
        assert!(reading.data.start <= reading.data.end && reading.data.end <= packet.len());
        assert!(fields.iter().all(|f| f.start + f.len <= packet.len()));
        assert!((0..packet.len()).all(|i| fields.iter().any(|f| f.covers(i))), "{standard:?}: no unexplained byte");
        assert!(!packets.label(&reading.key).is_empty());
        let _ = packets.read_report(packet, &reading);
        let _ = packets.read_event(packet, &reading);
    }
}

/// Bytes whose length field is right, so that they get past the first check.
fn complete(mut bytes: Vec<u8>) -> Vec<u8> {
    let length = (bytes.len() - 7) as u16;
    bytes[4..6].copy_from_slice(&length.to_be_bytes());
    bytes
}

proptest! {
    #[test]
    fn random_bytes(bytes in prop::collection::vec(any::<u8>(), 0..300)) {
        check(&bytes);
        if bytes.len() > 7 {
            check(&complete(bytes));
        }
    }

    #[test]
    fn damaged_packets(apid in 0u16..0x7FF, code in any::<u16>(), item in any::<u16>(), at in any::<prop::sample::Index>(),
                       mask in 1u8.., data in prop::collection::vec(any::<u8>(), 0..200)) {
        for standard in Standard::ALL {
            let packets = standard.packets();
            for direction in [Direction::Command, Direction::Telemetry] {
                let key = MessageKey { direction, apid, code: code.into(), item: Some(item.into()) };
                let packet = match direction {
                    Direction::Command => packets.encode_command(&CommandPacket { key, count: 1, ack: Ack::ALL, data: &data }),
                    Direction::Telemetry => packets.encode_telemetry(&TelemetryPacket { key, count: 1, time: 1.8e9, data: &data }),
                };
                let mut packet = packet.unwrap();
                check(&packet);
                assert_ne!(packets.read(&packet).unwrap().integrity, Integrity::Wrong);
                let at = at.index(packet.len());
                packet[at] ^= mask;
                check(&packet);
                check(&packet[..at]);
            }
        }
    }

    #[test]
    fn events_keep_their_text(id in any::<u16>(), text in "[ -~]{0,100}") {
        for standard in Standard::ALL {
            // The first F´ IDs belong to the command dispatcher.
            let id = u32::from(id) + 0x1_0000 * u32::from(standard == Standard::FPrime);
            let event = EventReport { id, severity: Some(Severity::Info), app: Some("APP".into()), native: None, text: text.clone() };
            let packet = standard.packets().encode_event(0x101, &event, 1, 1.8e9).unwrap();
            let read = standard.packets().read_event(&packet, &standard.packets().read(&packet).unwrap()).unwrap();
            prop_assert_eq!((read.id, read.text), (id, text.clone()));
        }
    }
}

#[test]
fn too_much_data_is_refused() {
    let key = MessageKey { direction: Direction::Command, apid: 1, code: 1, item: None };
    for standard in Standard::ALL {
        let packet = CommandPacket { key, count: 0, ack: Ack::ALL, data: &[0; 70_000] };
        assert!(standard.packets().encode_command(&packet).is_err());
    }
}
