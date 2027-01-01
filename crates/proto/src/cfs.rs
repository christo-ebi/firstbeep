//! NASA core Flight System (cFS), with the default headers of cFE.
//!
//! Command:   CCSDS header, function code, checksum (XOR), data.
//! Telemetry: CCSDS header, time (32 + 16 bits), four spare bytes, data.
//!
//! Source: nasa/cFE, `modules/msg/option_inc/default_cfe_msg_*.h`. The first
//! two bytes of a packet are its message ID (MID), so each kind of message has
//! an APID of its own. There is no service or structure ID. Telemetry has no
//! checksum, so damage has to be found in the frame around it.

use crate::checksum::xor8;
use crate::field::{Field, Fields, Part, PartSizes};
use crate::packet::*;
use crate::standard::*;
use crate::time::{self, CFE_LEN};

const COMMAND_DATA: usize = 8;
const SPARE_AT: usize = PRIMARY_LEN + CFE_LEN;
const SPARE_LEN: usize = 4;
const TELEMETRY_DATA: usize = SPARE_AT + SPARE_LEN;

/// All apps send their events through cFE event services: message 0x0808.
const EVENT_APID: u16 = 0x008;
/// Layout of `CFE_EVS_LongEventTlm`: app name, event ID and type, spacecraft
/// and processor ID, then a text of fixed size and two bytes of padding.
const APP_NAME_LEN: usize = 20;
const EVENT_IDS_LEN: usize = APP_NAME_LEN + 12;
const EVENT_TEXT_LEN: usize = 122;
const EVENT_PADDING: usize = 2;

/// What a mission can choose in its build of cFE.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct CfsFormat {
    /// Start of spacecraft time, in seconds since 1970.
    pub epoch: f64,
    /// The processor stores the lowest byte of a number first, as PCs do. cFE
    /// sends its events the way they are in memory. Headers are not affected.
    pub is_little: bool,
}

impl CfsFormat {
    pub const DEFAULT: CfsFormat = CfsFormat { epoch: time::EPOCH_1980, is_little: false };
}

pub struct Cfs {
    pub format: CfsFormat,
}

pub(crate) static CFS: Cfs = Cfs { format: CfsFormat::DEFAULT };

impl PacketStandard for Cfs {
    fn capabilities(&self) -> Capabilities {
        Capabilities {
            // An app counts the commands it accepted and refused.
            stages: &[Stage::Accepted],
            choose_reports: false,
            schedule: false,
            command_checksum: true,
            telemetry_checksum: false,
        }
    }

    fn encode_command(&self, packet: &CommandPacket) -> Result<Vec<u8>, EncodeError> {
        let head = [packet.key.code as u8 & 0x7F, 0];
        let mut bytes = assemble(header(&packet.key, packet.count), &[&head, packet.data])?;
        let checksum = xor8(&bytes);
        if let Some(byte) = bytes.get_mut(COMMAND_DATA - 1) {
            *byte = checksum;
        }
        Ok(bytes)
    }

    fn encode_telemetry(&self, packet: &TelemetryPacket) -> Result<Vec<u8>, EncodeError> {
        assemble(
            header(&packet.key, packet.count),
            &[&time::cfe(packet.time, self.format.epoch), &[0; SPARE_LEN], packet.data],
        )
    }

    fn read(&self, packet: &[u8]) -> Result<Reading, DecodeError> {
        let header = read_whole(packet)?;
        let is_command = header.direction == Direction::Command;
        let data_at = if is_command { COMMAND_DATA } else { TELEMETRY_DATA };
        if packet.len() < data_at {
            return Err(DecodeError::TooShort);
        }
        let function = packet.get(PRIMARY_LEN).map(|code| u32::from(code & 0x7F)).unwrap_or_default();
        let mut sizes = PartSizes { primary: PRIMARY_LEN as u32, ..Default::default() };
        let mut data = data_at..packet.len();
        let mut kind = MessageKind::Command;
        if is_command {
            (sizes.identifier, sizes.checksum) = (1, 1);
        } else {
            (sizes.time, sizes.padding) = (CFE_LEN as u32, SPARE_LEN as u32);
            kind = match header.apid {
                IDLE_APID => MessageKind::Idle,
                EVENT_APID => MessageKind::Event,
                _ => MessageKind::Housekeeping,
            };
        }
        if let Some(text) = event_text(packet).filter(|_| kind == MessageKind::Event) {
            data = data_at + EVENT_IDS_LEN..data_at + EVENT_IDS_LEN + text.len();
            sizes.identifier = EVENT_IDS_LEN as u32;
            sizes.padding += (EVENT_TEXT_LEN - text.len() + EVENT_PADDING) as u32;
        }
        let known = sizes.total();
        sizes.values = packet.len() as u32 - known;
        Ok(Reading {
            header,
            kind,
            key: MessageKey {
                direction: header.direction,
                apid: header.apid,
                code: if is_command { function } else { 0 },
                item: None,
            },
            time: if is_command {
                None
            } else {
                packet.get(PRIMARY_LEN..).and_then(|b| time::read_cfe(b, self.format.epoch))
            },
            ack: Ack::NONE.with(Stage::Accepted),
            integrity: match (is_command, xor8(packet)) {
                (false, _) => Integrity::NotChecked,
                (true, 0) => Integrity::Correct,
                (true, _) => Integrity::Wrong,
            },
            data,
            sizes,
        })
    }

    fn fields(&self, packet: &[u8]) -> Vec<Field> {
        let mut fields = Fields::new();
        if let Ok(reading) = self.read(packet) {
            describe(&mut fields, packet, &reading);
        }
        fields.finish()
    }

    fn label(&self, key: &MessageKey) -> String {
        match key.direction {
            Direction::Command => format!("MID 0x{:04X} FC {}", 0x1800 | key.apid, key.code),
            Direction::Telemetry => format!("MID 0x{:04X}", 0x0800 | key.apid),
        }
    }

    fn encode_report(&self, _: u16, _: &CommandReport, _: u16, _: f64) -> Result<Vec<u8>, EncodeError> {
        Err(EncodeError::NotSupported)
    }

    fn read_report(&self, _: &[u8], _: &Reading) -> Option<CommandReport> {
        None
    }

    fn encode_event(&self, _apid: u16, event: &EventReport, count: u16, time: f64) -> Result<Vec<u8>, EncodeError> {
        // CFE_EVS_EventType: 1 debug, 2 information, 3 error, 4 critical.
        let kind: u16 = match event.severity {
            None | Some(Severity::Info) => 2,
            Some(Severity::Low | Severity::Medium) => 3,
            Some(Severity::High) => 4,
        };
        let mut data = fixed_text(event.app.as_deref().unwrap_or_default(), APP_NAME_LEN);
        let bytes = |number: u16| if self.format.is_little { number.to_le_bytes() } else { number.to_be_bytes() };
        data.extend(bytes(event.id as u16));
        data.extend(bytes(kind));
        data.extend([0; 8]); // spacecraft and processor ID
        data.extend(fixed_text(&event.text, EVENT_TEXT_LEN));
        data.extend([0; EVENT_PADDING]);
        let key = MessageKey { direction: Direction::Telemetry, apid: EVENT_APID, code: 0, item: None };
        self.encode_telemetry(&TelemetryPacket { key, count, time, data: &data })
    }

    /// Reads any event with the app name and IDs, even one whose text has
    /// another length than cFE's default: an event must not get lost.
    fn read_event(&self, packet: &[u8], reading: &Reading) -> Option<EventReport> {
        if reading.kind != MessageKind::Event {
            return None;
        }
        let ids = TELEMETRY_DATA + APP_NAME_LEN;
        let name = packet.get(TELEMETRY_DATA..ids)?;
        // CFE_EVS_EventType.
        let number = |at| u16_at(packet, at).map(|n| if self.format.is_little { n.swap_bytes() } else { n });
        let (severity, native) = match number(ids + 2)? {
            1 => (Some(Severity::Info), Some("Debug")),
            2 => (Some(Severity::Info), Some("Information")),
            3 => (Some(Severity::Medium), Some("Error")),
            4 => (Some(Severity::High), Some("Critical")),
            _ => (None, None),
        };
        let id = u32::from(number(ids)?);
        let text = match event_text(packet) {
            Some(text) => String::from_utf8_lossy(text).into_owned(),
            None => format!("Event {id}, with a text of unexpected length"),
        };
        let app = Some(String::from_utf8_lossy(until_zero(name)).into_owned());
        Some(EventReport { id, severity, app, native, text })
    }
}

fn header(key: &MessageKey, count: u16) -> PrimaryHeader {
    PrimaryHeader { version: 0, direction: key.direction, secondary: true, apid: key.apid, count, length: 0 }
}

/// The text cut or filled with zeros to `len` bytes. One zero always ends it.
fn fixed_text(text: &str, len: usize) -> Vec<u8> {
    let mut bytes: Vec<u8> = text.bytes().take(len - 1).collect();
    bytes.resize(len, 0);
    bytes
}

fn until_zero(bytes: &[u8]) -> &[u8] {
    bytes.split(|b| *b == 0).next().unwrap_or_default()
}

/// The used part of an event's text, if the packet has the event layout.
fn event_text(packet: &[u8]) -> Option<&[u8]> {
    let at = TELEMETRY_DATA + EVENT_IDS_LEN;
    let whole = at + EVENT_TEXT_LEN + EVENT_PADDING;
    (packet.len() == whole).then(|| packet.get(at..at + EVENT_TEXT_LEN)).flatten().map(until_zero)
}

fn describe(fields: &mut Fields, packet: &[u8], reading: &Reading) {
    const HEAD: &str = "cFS header";
    fields.add_primary(&reading.header);
    if reading.header.direction == Direction::Command {
        let stored = packet.get(COMMAND_DATA - 1).copied().unwrap_or_default();
        let right = stored ^ xor8(packet);
        let value = if stored == right {
            format!("0x{stored:02X}, correct")
        } else {
            format!("0x{stored:02X}, wrong. Should be 0x{right:02X}")
        };
        fields.add(HEAD, Part::Identifier, "Function code", reading.key.code.to_string(), PRIMARY_LEN, 1);
        fields.add(HEAD, Part::Checksum, "Checksum (XOR)", value, COMMAND_DATA - 1, 1);
    } else {
        let made = reading.time.map_or("Not readable".into(), time::clock_ms);
        fields.add(HEAD, Part::Time, "Time", made, PRIMARY_LEN, CFE_LEN);
        fields.add(HEAD, Part::Padding, "Spare", format!("{SPARE_LEN} bytes"), SPARE_AT, SPARE_LEN);
    }
    let data = &reading.data;
    if let Some(event) = CFS.read_event(packet, reading) {
        const EVENT: &str = "Event";
        let at = TELEMETRY_DATA;
        fields.add(EVENT, Part::Identifier, "App", event.app.unwrap_or_default(), at, APP_NAME_LEN);
        fields.add(EVENT, Part::Identifier, "Event ID", event.id.to_string(), at + APP_NAME_LEN, 2);
        let rest = at + APP_NAME_LEN + 2;
        fields.add(EVENT, Part::Identifier, "Type and processor", "10 bytes".into(), rest, 10);
        fields.add(EVENT, Part::Values, "Text", event.text, data.start, data.len());
        let unused = packet.len() - data.end;
        fields.add(EVENT, Part::Padding, "Unused text space", format!("{unused} bytes"), data.end, unused);
    } else if !data.is_empty() {
        fields.add("Data", Part::Values, "Payload", format!("{} bytes", data.len()), data.start, data.len());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const T: f64 = 1_798_621_200.5;

    #[test]
    fn a_no_op_matches_bytes_worked_out_by_hand() {
        // CFE_ES_NOOP: message 0x1806, function code 0.
        let key = MessageKey { direction: Direction::Command, apid: 0x006, code: 0, item: None };
        let packet = CFS.encode_command(&CommandPacket { key, count: 0, ack: Ack::ALL, data: &[] }).unwrap();
        assert_eq!(packet, [0x18, 0x06, 0xC0, 0x00, 0x00, 0x01, 0x00, 0x20]);
        let reading = CFS.read(&packet).unwrap();
        assert_eq!((reading.integrity, reading.key), (Integrity::Correct, key));
        assert_eq!(CFS.label(&key), "MID 0x1806 FC 0");
        let mut broken = packet;
        broken[3] ^= 1;
        assert_eq!(CFS.read(&broken).unwrap().integrity, Integrity::Wrong);
    }

    #[test]
    fn telemetry_has_sixteen_bytes_of_header_and_no_checksum() {
        let key = MessageKey { direction: Direction::Telemetry, apid: 0x101, code: 0, item: None };
        let packet = CFS.encode_telemetry(&TelemetryPacket { key, count: 1, time: T, data: &[7; 24] }).unwrap();
        let reading = CFS.read(&packet).unwrap();
        assert_eq!((packet.len(), reading.sizes.values, reading.sizes.padding), (40, 24, 4));
        assert_eq!((reading.time, reading.integrity), (Some(T), Integrity::NotChecked));
    }

    #[test]
    fn an_event_always_costs_the_same() {
        let event = |text: &str| EventReport {
            native: None,
            id: 12,
            severity: Some(Severity::High),
            app: Some("EPS_PCU".into()),
            text: text.into(),
        };
        for text in ["Heater on", "x".repeat(300).as_str()] {
            let packet = CFS.encode_event(0, &event(text), 3, T).unwrap();
            let reading = CFS.read(&packet).unwrap();
            assert_eq!((packet.len(), reading.sizes.total()), (172, 172));
            let read = CFS.read_event(&packet, &reading).unwrap();
            assert_eq!((read.app.as_deref(), read.id), (Some("EPS_PCU"), 12));
            assert!(text.starts_with(&read.text) && !read.text.is_empty());
        }
    }

    #[test]
    fn an_event_with_another_text_length_is_not_lost() {
        let mut data = fixed_text("SAMPLE_APP", APP_NAME_LEN);
        data.extend([0, 3, 0, 4]); // ID 3, critical
        data.extend([0; 8]);
        data.extend(b"short text");
        let key = MessageKey { direction: Direction::Telemetry, apid: EVENT_APID, code: 0, item: None };
        let packet = CFS.encode_telemetry(&TelemetryPacket { key, count: 0, time: 0.0, data: &data }).unwrap();
        let event = CFS.read_event(&packet, &CFS.read(&packet).unwrap()).unwrap();
        assert_eq!((event.id, event.severity, event.native), (3, Some(Severity::High), Some("Critical")));
        assert_eq!(event.app.as_deref(), Some("SAMPLE_APP"));
    }
}
