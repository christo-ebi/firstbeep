//! NASA F´, with the default configuration of its CCSDS components.
//!
//! Command:   CCSDS header, packet type (2), opcode (4), arguments.
//! Telemetry: CCSDS header, packet type (2), packet ID (2), time (11), values.
//! Event:     CCSDS header, packet type (2), event ID (4), time (11), arguments.
//!
//! Source: nasa/fprime, `default/config/ComCfg.fpp`, `Svc/TlmPacketizer` and
//! `Fw/Cmd`. The APID is the type of packet, not the app: opcodes and IDs tell
//! which component it belongs to, and the dictionary what they mean. Packets
//! have no secondary header and no checksum.

use crate::field::{Field, Fields, Part, PartSizes};
use crate::packet::*;
use crate::standard::*;
use crate::time::{self, FPRIME_LEN};

// Packet types, which are also the APIDs.
const COMMAND: u16 = 0;
const CHANNEL: u16 = 1;
const EVENT: u16 = 2;
const FILE: u16 = 3;
const PACKETIZED: u16 = 4;
const DATA_PRODUCT: u16 = 5;

const TYPE_LEN: usize = 2;
const CODE_AT: usize = PRIMARY_LEN + TYPE_LEN;

// Events of `Svc/CmdDispatcher/CmdDispatcher.fpp`, counted from its base ID.
const DISPATCHED: u32 = 1;
const COMPLETED: u32 = 2;
const FAILED: u32 = 3;
const INVALID: u32 = 5;
/// Room for the events of the dispatcher.
const DISPATCHER_EVENTS: u32 = 0x100;

/// What a deployment chooses.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct FPrimeFormat {
    /// Base ID of the command dispatcher. The dictionary tells it.
    pub dispatcher: u32,
    /// Bytes of the length in front of a text, `FwSizeStoreType`. 1 to 8.
    pub text_length: u8,
}

impl FPrimeFormat {
    pub const DEFAULT: FPrimeFormat = FPrimeFormat { dispatcher: 0x0500, text_length: 2 };
}

pub struct FPrime {
    pub format: FPrimeFormat,
}

pub(crate) static FPRIME: FPrime = FPrime { format: FPrimeFormat::DEFAULT };

impl FPrime {
    /// The event of the command dispatcher with this ID, counted from its base.
    fn dispatcher_event(&self, id: u32) -> Option<u32> {
        id.checked_sub(self.format.dispatcher).filter(|event| *event < DISPATCHER_EVENTS)
    }

    /// Arguments that are one text and nothing else.
    fn only_text(&self, arguments: &[u8]) -> Option<String> {
        let (text, rest) = self.text(arguments)?;
        rest.is_empty().then(|| std::str::from_utf8(text).ok().map(String::from))?
    }

    fn stage_of(&self, id: u32) -> Option<(Stage, bool)> {
        match self.dispatcher_event(id)? {
            DISPATCHED => Some((Stage::Started, true)),
            COMPLETED => Some((Stage::Completed, true)),
            FAILED => Some((Stage::Completed, false)),
            INVALID => Some((Stage::Started, false)),
            _ => None,
        }
    }
}

impl PacketStandard for FPrime {
    fn capabilities(&self) -> Capabilities {
        Capabilities {
            stages: &[Stage::Started, Stage::Completed],
            choose_reports: false,
            schedule: false,
            command_checksum: false,
            telemetry_checksum: false,
        }
    }

    fn encode_command(&self, packet: &CommandPacket) -> Result<Vec<u8>, EncodeError> {
        let opcode = packet.key.code.to_be_bytes();
        assemble(header(Direction::Command, COMMAND, packet.count), &[&COMMAND.to_be_bytes(), &opcode, packet.data])
    }

    fn encode_telemetry(&self, packet: &TelemetryPacket) -> Result<Vec<u8>, EncodeError> {
        let (apid, code) = (packet.key.apid, packet.key.code.to_be_bytes());
        // Packet IDs have two bytes, channel and event IDs four.
        let id = if id_len(apid) == 2 { code.get(2..).unwrap_or_default() } else { &code };
        let body = [&apid.to_be_bytes(), id, &time::fprime(packet.time), packet.data];
        assemble(header(Direction::Telemetry, apid, packet.count), &body)
    }

    fn read(&self, packet: &[u8]) -> Result<Reading, DecodeError> {
        let header = read_whole(packet)?;
        let is_command = header.direction == Direction::Command;
        let mut sizes = PartSizes { primary: PRIMARY_LEN as u32, ..Default::default() };
        let kind = match (header.direction, header.apid) {
            (Direction::Command, _) => MessageKind::Command,
            (_, IDLE_APID) => MessageKind::Idle,
            (_, CHANNEL | PACKETIZED) => MessageKind::Housekeeping,
            (_, EVENT) => MessageKind::Event,
            (_, FILE) => MessageKind::File,
            _ => MessageKind::Other,
        };
        let id_len = if is_command { 4 } else { id_len(header.apid) };
        let mut reading = Reading {
            header,
            kind,
            key: MessageKey { direction: header.direction, apid: header.apid, code: 0, item: None },
            time: None,
            ack: Ack::NONE.with(Stage::Started).with(Stage::Completed),
            integrity: Integrity::NotChecked,
            data: PRIMARY_LEN..packet.len(),
            sizes,
        };
        if id_len > 0 {
            let id = if id_len == 2 { u16_at(packet, CODE_AT).map(u32::from) } else { u32_at(packet, CODE_AT) };
            reading.key.code = id.ok_or(DecodeError::TooShort)?;
            sizes.identifier = (TYPE_LEN + id_len) as u32;
            reading.data.start = CODE_AT + id_len;
            if !is_command {
                reading.time = packet.get(reading.data.start..).and_then(time::read_fprime);
                reading.data.start += FPRIME_LEN;
                sizes.time = FPRIME_LEN as u32;
            }
            if reading.data.start > packet.len() {
                return Err(DecodeError::TooShort);
            }
        }
        if kind == MessageKind::Event && self.stage_of(reading.key.code).is_some() {
            reading.kind = MessageKind::CommandReport;
        }
        sizes.values = (packet.len() - reading.data.start) as u32;
        reading.sizes = sizes;
        Ok(reading)
    }

    fn fields(&self, packet: &[u8]) -> Vec<Field> {
        let mut fields = Fields::new();
        if let Ok(reading) = self.read(packet) {
            describe(&mut fields, &reading);
        }
        fields.finish()
    }

    fn label(&self, key: &MessageKey) -> String {
        match (key.direction, key.apid) {
            (Direction::Command, _) => format!("Opcode 0x{:04X}", key.code),
            (_, CHANNEL) => format!("Channel 0x{:04X}", key.code),
            (_, PACKETIZED) => format!("Packet {}", key.code),
            (_, EVENT) => format!("Event 0x{:04X}", key.code),
            (_, FILE) => "File".into(),
            (_, DATA_PRODUCT) => "Data product".into(),
            (_, apid) => format!("Type {apid}"),
        }
    }

    fn encode_report(&self, _apid: u16, report: &CommandReport, count: u16, time: f64) -> Result<Vec<u8>, EncodeError> {
        let Request::Opcode(opcode) = report.request else { return Err(EncodeError::NotSupported) };
        let id = match (report.stage, report.ok) {
            (Stage::Started, true) => DISPATCHED,
            (Stage::Completed, true) => COMPLETED,
            (Stage::Completed | Stage::Progress, false) => FAILED,
            (Stage::Accepted | Stage::Started, false) => INVALID,
            (Stage::Accepted | Stage::Progress, true) => return Err(EncodeError::NotSupported),
        };
        let mut data = opcode.to_be_bytes().to_vec();
        match id {
            DISPATCHED => data.extend(0i32.to_be_bytes()), // port of the component
            FAILED => data.push(report.failure.unwrap_or(1) as u8), // response of the component
            _ => {}
        }
        let key =
            MessageKey { direction: Direction::Telemetry, apid: EVENT, code: self.format.dispatcher + id, item: None };
        self.encode_telemetry(&TelemetryPacket { key, count, time, data: &data })
    }

    fn read_report(&self, packet: &[u8], reading: &Reading) -> Option<CommandReport> {
        if reading.kind != MessageKind::CommandReport {
            return None;
        }
        let (stage, ok) = self.stage_of(reading.key.code)?;
        let failure =
            packet.get(reading.data.start + 4).filter(|_| self.dispatcher_event(reading.key.code) == Some(FAILED));
        let request = Request::Opcode(u32_at(packet, reading.data.start)?);
        Some(CommandReport { request, stage, ok, failure: failure.map(|f| u16::from(*f)) })
    }

    /// The numbers of `Fw.CmdResponse` (`Fw/Cmd/Cmd.fpp`). An InvalidCommand
    /// event carries none.
    fn failure(&self, report: &CommandReport) -> Option<Failure> {
        let text = match report.failure {
            None if report.stage == Stage::Started => "Invalid opcode",
            None => return None,
            Some(1) => "Invalid opcode",
            Some(2) => "Failed validation",
            Some(3) => "The command could not be decoded",
            Some(4) => "Execution error",
            Some(5) => "The component is busy",
            Some(6) => return Some(Failure::Unknown("Tracking was cleared, so the outcome is unknown".into())),
            Some(7) => return Some(Failure::Unknown("Dispatched without tracking, so the outcome is unknown".into())),
            Some(other) => return Some(Failure::Refused(format!("Failure code {other}"))),
        };
        Some(Failure::Refused(text.into()))
    }

    /// An event with one text argument: its length, then the text.
    fn encode_event(&self, _apid: u16, event: &EventReport, count: u16, time: f64) -> Result<Vec<u8>, EncodeError> {
        let text: Vec<u8> = event.text.bytes().take(usize::from(u8::MAX)).collect();
        let mut data = vec![];
        self.write_text(&String::from_utf8_lossy(&text), &mut data);
        let key = MessageKey { direction: Direction::Telemetry, apid: EVENT, code: event.id, item: None };
        self.encode_telemetry(&TelemetryPacket { key, count, time, data: &data })
    }

    fn text_length_bytes(&self) -> usize {
        self.format.text_length.into()
    }

    /// `Svc.TlmChan` puts as many channels into a packet as fit: ID, time and
    /// value of each. Only the dictionary knows how long a value is.
    fn following(&self, packet: &[u8], reading: &Reading, used: usize) -> Option<Reading> {
        if reading.key.apid != CHANNEL || reading.key.direction != Direction::Telemetry {
            return None;
        }
        let at = reading.data.start.checked_add(used)?;
        let start = at + 4 + FPRIME_LEN;
        let time = packet.get(at + 4..start).and_then(time::read_fprime);
        let mut next = reading.clone();
        (next.key.code, next.time, next.data.start) = (u32_at(packet, at)?, time, start);
        Some(next)
    }

    /// The arguments are only known to the dictionary. A single text is shown
    /// as it is; anything else is still listed, by its ID.
    fn read_event(&self, packet: &[u8], reading: &Reading) -> Option<EventReport> {
        if reading.kind != MessageKind::Event {
            return None;
        }
        let arguments = packet.get(reading.data.clone())?;
        let id = reading.key.code;
        let text = self
            .only_text(arguments)
            .unwrap_or_else(|| format!("Event 0x{id:04X}, {} bytes of arguments", arguments.len()));
        // The dictionary knows how severe an event is, not the packet.
        Some(EventReport { id, severity: None, app: None, native: None, text })
    }
}

fn header(direction: Direction, apid: u16, count: u16) -> PrimaryHeader {
    PrimaryHeader { version: 0, direction, secondary: false, apid, count, length: 0 }
}

/// Bytes of the ID after the packet type. Zero where there is none.
fn id_len(apid: u16) -> usize {
    match apid {
        CHANNEL | EVENT => 4,
        PACKETIZED => 2,
        _ => 0,
    }
}

fn describe(fields: &mut Fields, reading: &Reading) {
    const HEAD: &str = "F´ header";
    fields.add_primary(&reading.header);
    let ids = reading.sizes.identifier as usize;
    if ids > 0 {
        let kind = match (reading.header.direction, reading.header.apid) {
            (Direction::Command, _) => "Command",
            (_, CHANNEL) => "Telemetry channel",
            (_, EVENT) => "Event",
            _ => "Telemetry packet",
        };
        let code = reading.key.code;
        let (name, value) = match kind {
            "Command" => ("Opcode", format!("0x{code:08X}")),
            "Event" => ("Event ID", format!("0x{code:08X}")),
            "Telemetry channel" => ("Channel ID", format!("0x{code:08X}")),
            _ => ("Packet ID", code.to_string()),
        };
        fields.add(HEAD, Part::Identifier, "Packet type", kind.into(), PRIMARY_LEN, TYPE_LEN);
        fields.add(HEAD, Part::Identifier, name, value, CODE_AT, ids - TYPE_LEN);
    }
    if reading.sizes.time > 0 {
        let made = reading.time.map_or("Not readable".into(), time::clock_ms);
        fields.add(HEAD, Part::Time, "Time", made, reading.data.start - FPRIME_LEN, FPRIME_LEN);
    }
    let data = &reading.data;
    if !data.is_empty() {
        fields.add("Data", Part::Values, "Payload", format!("{} bytes", data.len()), data.start, data.len());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const T: f64 = 1_798_621_200.5;

    #[test]
    fn a_command_matches_bytes_worked_out_by_hand() {
        let key = MessageKey { direction: Direction::Command, apid: COMMAND, code: 0x0501, item: None };
        let packet = FPRIME.encode_command(&CommandPacket { key, count: 2, ack: Ack::ALL, data: &[] }).unwrap();
        // Command without secondary header, APID 0 | count 2 | 12 - 7 |
        // type 0 | opcode.
        assert_eq!(packet, [0x10, 0x00, 0xC0, 0x02, 0x00, 0x05, 0, 0, 0, 0, 0x05, 0x01]);
        assert_eq!(FPRIME.read(&packet).unwrap().key, key);
    }

    #[test]
    fn a_telemetry_packet_carries_its_own_time() {
        let key = MessageKey { direction: Direction::Telemetry, apid: PACKETIZED, code: 4, item: None };
        let packet = FPRIME.encode_telemetry(&TelemetryPacket { key, count: 1, time: T, data: &[7; 24] }).unwrap();
        let reading = FPRIME.read(&packet).unwrap();
        assert_eq!((packet.len(), reading.sizes.values, reading.time), (45, 24, Some(T)));
        assert_eq!((reading.key, FPRIME.label(&key).as_str()), (key, "Packet 4"));
    }

    #[test]
    fn command_results_arrive_as_dispatcher_events() {
        let results = [(Stage::Started, None), (Stage::Completed, None), (Stage::Completed, Some(4))];
        for (stage, failure) in results {
            let report = CommandReport { request: Request::Opcode(0x1201), stage, ok: failure.is_none(), failure };
            let packet = FPRIME.encode_report(0, &report, 1, T).unwrap();
            let reading = FPRIME.read(&packet).unwrap();
            assert_eq!(FPRIME.read_report(&packet, &reading), Some(report));
            assert_eq!(FPRIME.read_event(&packet, &reading), None);
        }
    }

    #[test]
    fn failures_are_named_as_fprime_defines_them() {
        let refused = |failure, stage| {
            let report = CommandReport { request: Request::Opcode(1), stage, ok: false, failure };
            FPRIME.failure(&report)
        };
        let names = [(1, "Invalid opcode"), (2, "Failed validation"), (4, "Execution error"), (9, "Failure code 9")];
        for (number, name) in names {
            assert_eq!(refused(Some(number), Stage::Completed), Some(Failure::Refused(name.into())));
        }
        for number in [6, 7] {
            assert!(matches!(refused(Some(number), Stage::Completed), Some(Failure::Unknown(_))));
        }
        assert_eq!(refused(None, Stage::Started), Some(Failure::Refused("Invalid opcode".into())));
    }

    #[test]
    fn an_event_with_other_arguments_is_not_lost() {
        let key = MessageKey { direction: Direction::Telemetry, apid: EVENT, code: 0x0600, item: None };
        let data = [0, 0, 0, 7];
        let packet = FPRIME.encode_telemetry(&TelemetryPacket { key, count: 0, time: 0.0, data: &data }).unwrap();
        let event = FPRIME.read_event(&packet, &FPRIME.read(&packet).unwrap()).unwrap();
        assert_eq!(event.text, "Event 0x0600, 4 bytes of arguments");
    }
}
