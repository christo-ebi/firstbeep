//! ECSS-E-ST-70-41C, the Packet Utilization Standard (PUS-C).
//!
//! Command:   CCSDS header, version and acknowledge flags, service, subtype,
//!            source ID, data, CRC-16.
//! Telemetry: CCSDS header, version, service, subtype, message count,
//!            destination ID, time, data, CRC-16.
//!
//! The standard leaves the time format and the size of report, event and
//! function IDs to each mission, see [`PusFormat`].

use arbitrary_int::{u11, u14};
use spacepackets::SpHeader;
use spacepackets::ecss::tc::{AckFlags, PusTcCreator, PusTcSecondaryHeader};
use spacepackets::ecss::tm::{PusTmCreator, PusTmSecondaryHeader};
use spacepackets::ecss::{CreatorConfig, MessageTypeId};

use crate::checksum::crc16;
use crate::field::{Field, Fields, Part, PartSizes};
use crate::packet::*;
use crate::standard::*;
use crate::time::{self, TimeFormat};

const COMMAND_DATA: usize = 11;
const TIME_AT: usize = 13;
const CRC_LEN: usize = 2;
/// Most data a packet can hold: 16 bits of length, less the headers.
const MAX_DATA: usize = 65_000;

/// What the standard leaves to each mission.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct PusFormat {
    pub time: TimeFormat,
    /// Bytes of a housekeeping structure ID (SID), an event ID and a function ID.
    pub report_id: u8,
    pub event_id: u8,
    pub function_id: u8,
    /// Bytes of the step that reports of progress name. 0 if they name none.
    pub step_id: u8,
    /// Identifies this ground system as the sender of a command.
    pub source_id: u16,
}

impl PusFormat {
    pub const DEFAULT: PusFormat =
        PusFormat { time: TimeFormat::DEFAULT, report_id: 2, event_id: 2, function_id: 1, step_id: 0, source_id: 1 };

    /// Bytes of the ID that comes first in the data of a message.
    fn id_len(&self, direction: Direction, service: u8, subtype: u8) -> usize {
        let len = match (direction, service, subtype) {
            (Direction::Telemetry, 3, 25 | 26) => self.report_id,
            (Direction::Telemetry, 5, 1..=4) => self.event_id,
            (Direction::Command, 8, 1) => self.function_id,
            _ => 0,
        };
        len.into()
    }
}

pub struct Pus {
    pub format: PusFormat,
}

pub(crate) static PUS: Pus = Pus { format: PusFormat::DEFAULT };

impl Pus {
    /// Where the data of a packet starts.
    fn data_at(&self, direction: Direction) -> usize {
        match direction {
            Direction::Command => COMMAND_DATA,
            Direction::Telemetry => TIME_AT + self.format.time.bytes(),
        }
    }

    /// Report, event or function ID, as it stands at the start of the data.
    fn id_bytes(&self, key: &MessageKey) -> Vec<u8> {
        let (service, subtype) = service_of(key.code);
        let len = self.format.id_len(key.direction, service, subtype);
        let bytes = key.item.unwrap_or_default().to_be_bytes();
        bytes.iter().skip(bytes.len().saturating_sub(len)).copied().collect()
    }

    /// The report, event or function ID at the start of the data, and its length.
    fn read_id(&self, direction: Direction, service: u8, subtype: u8, data: &[u8]) -> (Option<u32>, usize) {
        let len = self.format.id_len(direction, service, subtype);
        match data.get(..len) {
            Some(bytes) if len > 0 => (Some(bytes.iter().fold(0, |id, byte| id << 8 | u32::from(*byte))), len),
            _ => (None, 0),
        }
    }
}

/// Service and subtype as one number, for [`MessageKey::code`].
const fn code(service: u8, subtype: u8) -> u32 {
    (service as u32) << 8 | subtype as u32
}

fn service_of(code: u32) -> (u8, u8) {
    let [_, _, service, subtype] = code.to_be_bytes();
    (service, subtype)
}

/// A failure code: two bytes, or one if there are no more.
fn code_at(data: &[u8], at: usize) -> Option<u16> {
    match data.get(at..)? {
        [code] => Some(u16::from(*code)),
        rest => u16_at(rest, 0),
    }
}

const INSERT_ACTIVITY: u32 = code(11, 4);

impl PacketStandard for Pus {
    fn capabilities(&self) -> Capabilities {
        Capabilities {
            stages: &Stage::ALL,
            choose_reports: true,
            schedule: true,
            command_checksum: true,
            telemetry_checksum: true,
        }
    }

    fn encode_command(&self, packet: &CommandPacket) -> Result<Vec<u8>, EncodeError> {
        if packet.data.len() > MAX_DATA {
            return Err(EncodeError::TooLong);
        }
        let (service, subtype) = service_of(packet.key.code);
        // Clause 7.4.4.1d gives acceptance bit 3 and completion bit 0, and clause 7.2.2
        // calls the most significant bit "Bit 0". So acceptance is the lowest bit, 0001.
        // The library counts from the other end, so its names are the wrong way round.
        let flags = AckFlags::builder()
            .with_completion(packet.ack.asks(Stage::Accepted))
            .with_progress(packet.ack.asks(Stage::Started))
            .with_start(packet.ack.asks(Stage::Progress))
            .with_acceptance(packet.ack.asks(Stage::Completed))
            .build();
        let data = [self.id_bytes(&packet.key).as_slice(), packet.data].concat();
        let header = PusTcSecondaryHeader::new(MessageTypeId::new(service, subtype), flags, self.format.source_id);
        PusTcCreator::new(primary(packet.key.apid, packet.count), header, &data, CreatorConfig::default())
            .to_vec()
            .map_err(|_| EncodeError::TooLong)
    }

    fn encode_telemetry(&self, packet: &TelemetryPacket) -> Result<Vec<u8>, EncodeError> {
        if packet.data.len() > MAX_DATA {
            return Err(EncodeError::TooLong);
        }
        let (service, subtype) = service_of(packet.key.code);
        let identifier = self.id_bytes(&packet.key);
        let data = [identifier.as_slice(), packet.data].concat();
        let stamp = self.format.time.write(packet.time);
        let header = PusTmSecondaryHeader::new(MessageTypeId::new(service, subtype), packet.count, 0, &stamp);
        PusTmCreator::new(primary(packet.key.apid, packet.count), header, &data, CreatorConfig::default())
            .to_vec()
            .map_err(|_| EncodeError::TooLong)
    }

    fn read(&self, packet: &[u8]) -> Result<Reading, DecodeError> {
        let header = read_whole(packet)?;
        let is_command = header.direction == Direction::Command;
        let data_at = self.data_at(header.direction);
        let time = self.format.time;
        let end = packet.len().checked_sub(CRC_LEN).filter(|end| *end >= data_at).ok_or(DecodeError::TooShort)?;
        let (Some(ack), Some(code)) = (packet.get(PRIMARY_LEN), u16_at(packet, PRIMARY_LEN + 1)) else {
            return Err(DecodeError::TooShort);
        };
        let (service, subtype) = service_of(u32::from(code));
        let data = packet.get(data_at..end).unwrap_or_default();
        let (item, item_len) = self.read_id(header.direction, service, subtype, data);

        let mut sizes =
            PartSizes { primary: 6, checksum: CRC_LEN as u32, identifier: item_len as u32, ..Default::default() };
        let insert = is_command && u32::from(code) == INSERT_ACTIVITY && self.read_schedule(packet).is_some();
        // The time tag of a scheduled command, or the time of a report.
        sizes.time = if insert || !is_command { time.bytes() as u32 } else { 0 };
        sizes.secondary = (data_at - PRIMARY_LEN) as u32 - if is_command { 0 } else { sizes.time };
        if insert {
            sizes.identifier = 1;
        }
        let known = sizes.total();
        sizes.values = packet.len() as u32 - known;

        Ok(Reading {
            header,
            kind: kind_of(header.direction, header.apid, service),
            key: MessageKey { direction: header.direction, apid: header.apid, code: u32::from(code), item },
            time: if is_command { None } else { packet.get(TIME_AT..).and_then(|b| time.read(b)) },
            ack: if is_command { Ack::from_bits(*ack) } else { Ack::NONE },
            integrity: if crc16(packet) == 0 { Integrity::Correct } else { Integrity::Wrong },
            data: data_at + item_len..end,
            sizes,
        })
    }

    fn fields(&self, packet: &[u8]) -> Vec<Field> {
        let mut fields = Fields::new();
        if let Ok(reading) = self.read(packet) {
            describe(&mut fields, packet, &reading, self.format.time, self.read_schedule(packet));
        }
        fields.finish()
    }

    fn label(&self, key: &MessageKey) -> String {
        let (service, subtype) = service_of(key.code);
        let kind = if key.direction == Direction::Command { "TC" } else { "TM" };
        let name = match (key.direction, service) {
            (Direction::Telemetry, 3) => "SID",
            (Direction::Telemetry, 5) => "event",
            _ => "function",
        };
        let item = key.item.map(|i| format!(" {name} {i}")).unwrap_or_default();
        format!("{kind}[{service},{subtype}]{item}")
    }

    fn encode_report(&self, apid: u16, report: &CommandReport, count: u16, time: f64) -> Result<Vec<u8>, EncodeError> {
        let Request::Packet(request) = report.request else { return Err(EncodeError::NotSupported) };
        let success = match report.stage {
            Stage::Accepted => 1,
            Stage::Started => 3,
            Stage::Progress => 5,
            Stage::Completed => 7,
        };
        let subtype = success + u8::from(!report.ok);
        let key = MessageKey { direction: Direction::Telemetry, apid, code: code(1, subtype), item: None };
        // A failure notice follows the request it is about.
        let failure = report.failure.filter(|_| !report.ok).map(u16::to_be_bytes);
        let data = [request.as_slice(), failure.as_ref().map(|f| f.as_slice()).unwrap_or_default()].concat();
        self.encode_telemetry(&TelemetryPacket { key, count, time, data: &data })
    }

    fn read_report(&self, packet: &[u8], reading: &Reading) -> Option<CommandReport> {
        let (1, subtype) = service_of(reading.key.code) else { return None };
        let stage = match subtype {
            1 | 2 => Stage::Accepted,
            3 | 4 => Stage::Started,
            5 | 6 => Stage::Progress,
            7 | 8 => Stage::Completed,
            _ => return None,
        };
        let data = packet.get(reading.data.clone())?;
        let request = Request::Packet(*data.first_chunk::<4>()?);
        let ok = subtype % 2 == 1;
        let step = if stage == Stage::Progress { usize::from(self.format.step_id) } else { 0 };
        Some(CommandReport { request, stage, ok, failure: code_at(data, 4 + step).filter(|_| !ok) })
    }

    fn encode_event(&self, apid: u16, event: &EventReport, count: u16, time: f64) -> Result<Vec<u8>, EncodeError> {
        let subtype = match event.severity {
            None | Some(Severity::Info) => 1,
            Some(Severity::Low) => 2,
            Some(Severity::Medium) => 3,
            Some(Severity::High) => 4,
        };
        let key = MessageKey { direction: Direction::Telemetry, apid, code: code(5, subtype), item: Some(event.id) };
        self.encode_telemetry(&TelemetryPacket { key, count, time, data: event.text.as_bytes() })
    }

    fn read_event(&self, packet: &[u8], reading: &Reading) -> Option<EventReport> {
        let severity = match service_of(reading.key.code) {
            (5, 1) => Severity::Info,
            (5, 2) => Severity::Low,
            (5, 3) => Severity::Medium,
            (5, 4) => Severity::High,
            _ => return None,
        };
        // Texts of a fixed size are filled with zeros.
        let text = String::from_utf8_lossy(packet.get(reading.data.clone())?).trim_end_matches('\0').to_string();
        Some(EventReport { id: reading.key.item?, severity: Some(severity), app: None, native: None, text })
    }

    /// TC[11,4] with one activity, no sub-schedule and no group.
    fn encode_schedule(&self, apid: u16, release: f64, command: &[u8], count: u16) -> Result<Vec<u8>, EncodeError> {
        let data = [&[1u8], self.format.time.write(release).as_slice(), command].concat();
        let key = MessageKey { direction: Direction::Command, apid, code: INSERT_ACTIVITY, item: None };
        self.encode_command(&CommandPacket { key, count, ack: Ack::ALL, data: &data })
    }

    fn read_schedule<'a>(&self, packet: &'a [u8]) -> Option<(f64, &'a [u8])> {
        if u32::from(u16_at(packet, PRIMARY_LEN + 1)?) != INSERT_ACTIVITY {
            return None;
        }
        let data = packet.get(COMMAND_DATA..packet.len().checked_sub(CRC_LEN)?)?;
        let (1, rest) = data.split_first().map(|(n, rest)| (*n, rest))? else { return None };
        let command = rest.get(self.format.time.bytes()..)?;
        // The shortest command there is.
        (command.len() >= COMMAND_DATA + CRC_LEN).then_some((self.format.time.read(rest)?, command))
    }
}

fn primary(apid: u16, count: u16) -> SpHeader {
    SpHeader::new_for_unseg_tc(u11::new(apid & MAX_APID), u14::new(count & MAX_COUNT), 0)
}

fn kind_of(direction: Direction, apid: u16, service: u8) -> MessageKind {
    match (direction, service) {
        (Direction::Command, _) => MessageKind::Command,
        _ if apid == IDLE_APID => MessageKind::Idle,
        (_, 1) => MessageKind::CommandReport,
        (_, 3) => MessageKind::Housekeeping,
        (_, 5) => MessageKind::Event,
        (_, 23) => MessageKind::File,
        _ => MessageKind::Other,
    }
}

fn describe(fields: &mut Fields, packet: &[u8], reading: &Reading, format: TimeFormat, schedule: Option<(f64, &[u8])>) {
    const HEAD: &str = "PUS header";
    let byte = |at: usize| packet.get(at).copied().unwrap_or_default();
    let (service, subtype) = service_of(reading.key.code);
    let end = reading.data.end;
    fields.add_primary(&reading.header);
    let version = match byte(6) >> 4 {
        1 => "1 (PUS-A)".into(),
        2 => "2 (PUS-C)".into(),
        v => v.to_string(),
    };
    fields.add(HEAD, Part::SecondaryHeader, "PUS version", version, 6, 1);
    let ids_at = COMMAND_DATA - 2;
    if reading.header.direction == Direction::Command {
        let bits = reading.ack.bits();
        fields.add(HEAD, Part::SecondaryHeader, "Acknowledge", format!("{} ({bits:04b})", asked(reading.ack)), 6, 1);
    }
    fields.add(HEAD, Part::SecondaryHeader, "Service", format!("ST[{service:02}]"), 7, 1);
    fields.add(HEAD, Part::SecondaryHeader, "Subtype", subtype.to_string(), 8, 1);
    let id = |at| u16_at(packet, at).unwrap_or_default().to_string();
    if reading.header.direction == Direction::Command {
        fields.add(HEAD, Part::SecondaryHeader, "Source ID", id(ids_at), ids_at, 2);
    } else {
        fields.add(HEAD, Part::SecondaryHeader, "Message count", id(ids_at), ids_at, 2);
        fields.add(HEAD, Part::SecondaryHeader, "Destination ID", id(ids_at + 2), ids_at + 2, 2);
        let made = reading.time.map_or("Not readable".into(), time::clock_ms);
        fields.add(HEAD, Part::Time, "Time", made, TIME_AT, format.bytes());
    }
    if let Some((release, inner)) = schedule.filter(|_| reading.header.direction == Direction::Command) {
        describe_schedule(fields, release, inner, format.bytes());
    } else {
        describe_data(fields, reading, service);
    }
    let stored = u16_at(packet, end).unwrap_or_default();
    let value = match reading.integrity {
        Integrity::Correct => format!("0x{stored:04X}, correct"),
        _ => format!("0x{stored:04X}, wrong. Should be 0x{:04X}", crc16(packet.get(..end).unwrap_or_default())),
    };
    fields.add("Checksum", Part::Checksum, "CRC-16", value, end, CRC_LEN);
}

fn describe_data(fields: &mut Fields, reading: &Reading, service: u8) {
    let data = &reading.data;
    if let Some(item) = reading.key.item {
        let name = match service {
            3 => "Report ID (SID)",
            5 => "Event ID",
            _ => "Function ID",
        };
        let len = reading.sizes.identifier as usize;
        fields.add("Data", Part::Identifier, name, item.to_string(), data.start - len, len);
    }
    if !data.is_empty() {
        let name = if reading.header.direction == Direction::Command { "Application data" } else { "Source data" };
        fields.add("Data", Part::Values, name, format!("{} bytes", data.len()), data.start, data.len());
    }
}

fn describe_schedule(fields: &mut Fields, release: f64, inner: &[u8], time_len: usize) {
    const GROUP: &str = "Scheduled command";
    let inner_at = COMMAND_DATA + 1 + time_len;
    let head = PrimaryHeader::read(inner);
    let days = (release / 86_400.0).floor() as i64;
    let (y, m, d) = date(days);
    let stamp = format!("{y:04}-{m:02}-{d:02}T{}", time::clock_ms(release));
    fields.add(GROUP, Part::Identifier, "Activities", "1".into(), COMMAND_DATA, 1);
    fields.add(GROUP, Part::Time, "Release time", stamp, COMMAND_DATA + 1, time_len);
    if let Some(head) = head {
        fields.add_apid(GROUP, Part::Values, "Request APID", head.apid, inner_at);
        fields.add(GROUP, Part::Values, "Request count", head.count.to_string(), inner_at + 2, 2);
    }
    if let Some([ack, service, subtype]) = inner.get(PRIMARY_LEN..).and_then(|b| b.first_chunk::<3>()) {
        let value = format!("TC[{service},{subtype}], ack {}", asked(Ack::from_bits(*ack)));
        fields.add(GROUP, Part::Values, "Request type", value, inner_at + PRIMARY_LEN, 3);
    }
    fields.add(GROUP, Part::Values, "Whole request", format!("{} bytes", inner.len()), inner_at, inner.len());
}

/// The success reports asked for, in words.
fn asked(ack: Ack) -> String {
    match ack {
        Ack::ALL => "all".into(),
        Ack::NONE => "none".into(),
        some => {
            let names = Stage::ALL.into_iter().filter(|s| some.asks(*s)).map(|s| s.label().to_lowercase());
            names.collect::<Vec<_>>().join(", ")
        }
    }
}

/// Calendar date of a day counted from 1970 (Howard Hinnant's algorithm).
fn date(days: i64) -> (i64, i64, i64) {
    let days = days + 719_468;
    let era = days.div_euclid(146_097);
    let day_of_era = days - era * 146_097;
    let year = (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year + year / 4 - year / 100);
    let shifted = (5 * day_of_year + 2) / 153;
    let month = if shifted < 10 { shifted + 3 } else { shifted - 9 };
    (year + era * 400 + i64::from(month <= 2), month, day_of_year - (153 * shifted + 2) / 5 + 1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use spacepackets::ecss::PusPacket;
    use spacepackets::ecss::tc::PusTcReader;
    use spacepackets::ecss::tm::PusTmReader;

    const T: f64 = 1_798_621_200.5;

    fn ping(ack: Ack) -> Vec<u8> {
        let key = MessageKey { direction: Direction::Command, apid: 0x100, code: code(17, 1), item: None };
        PUS.encode_command(&CommandPacket { key, count: 5, ack, data: &[] }).unwrap()
    }

    #[test]
    fn a_ping_matches_bytes_worked_out_by_hand() {
        let packet = ping(Ack::ALL);
        // Command with secondary header, APID 0x100 | unsegmented, count 5 |
        // 13 - 7 | PUS-C, all reports | 17, 1 | source 1.
        assert_eq!(packet[..11], [0x19, 0x00, 0xC0, 0x05, 0x00, 0x06, 0x2F, 17, 1, 0, 1]);
        assert_eq!(packet.len(), 13);
        let accept_and_complete = Ack::NONE.with(Stage::Accepted).with(Stage::Completed);
        assert_eq!((ping(Ack::NONE)[6], ping(accept_and_complete)[6]), (0x20, 0x29));
        // One at a time, because 1001 is the same from both ends.
        let alone = Stage::ALL.map(|stage| ping(Ack::NONE.with(stage))[6]);
        assert_eq!(alone, [0x21, 0x22, 0x24, 0x28]);
        assert_eq!(PUS.read(&ping(Ack::NONE.with(Stage::Started))).unwrap().ack, Ack::NONE.with(Stage::Started));
    }

    #[test]
    fn housekeeping_agrees_with_another_reader() {
        let key = MessageKey { direction: Direction::Telemetry, apid: 0x101, code: code(3, 25), item: Some(2) };
        let packet = PUS.encode_telemetry(&TelemetryPacket { key, count: 7, time: T, data: &[9; 24] }).unwrap();
        assert_eq!(packet.len(), 48);
        let other = PusTmReader::new(&packet, 7).unwrap();
        assert_eq!((other.service_type_id(), other.message_subtype_id()), (3, 25));
        let reading = PUS.read(&packet).unwrap();
        assert_eq!((reading.key, reading.time, reading.data.clone()), (key, Some(T), 22..46));
        assert_eq!((reading.sizes.values, reading.sizes.overhead()), (24, 24));
        assert_eq!(PUS.label(&key), "TM[3,25] SID 2");
    }

    #[test]
    fn scheduled_commands_are_wrapped_whole() {
        let inner = ping(Ack::NONE);
        let packet = PUS.encode_schedule(0x100, 1_798_633_800.0, &inner, 8).unwrap();
        let other = PusTcReader::new(&packet).unwrap();
        assert_eq!((other.service_type_id(), other.message_subtype_id()), (11, 4));
        assert_eq!(PUS.read_schedule(&packet), Some((1_798_633_800.0, inner.as_slice())));
        let fields = PUS.fields(&packet);
        let release = fields.iter().find(|f| f.name == "Release time").unwrap();
        assert!(release.value.starts_with("2026-12-30T12:30:00"));
        assert_eq!(PUS.read(&packet).unwrap().sizes.values as usize, inner.len());
        assert_eq!(PUS.read_schedule(&inner), None);
    }

    #[test]
    fn a_mission_can_choose_its_time_and_ids() {
        // A telemetry header of 11 bytes, with 4 bytes of time.
        let time = TimeFormat::cuc(4, 0, 0.0);
        let pus = Pus { format: PusFormat { time, report_id: 1, function_id: 2, ..PusFormat::DEFAULT } };
        let key = MessageKey { direction: Direction::Telemetry, apid: 0x101, code: code(3, 25), item: Some(7) };
        let packet = pus.encode_telemetry(&TelemetryPacket { key, count: 9, time: 258.0, data: &[1, 2] }).unwrap();
        assert_eq!(packet.len(), 6 + 11 + 1 + 2 + 2);
        assert_eq!(packet[13..20], [0, 0, 1, 2, 7, 1, 2]);
        let reading = pus.read(&packet).unwrap();
        assert_eq!((reading.key, reading.time, reading.data), (key, Some(258.0), 18..20));
        assert_eq!((reading.sizes.time, reading.sizes.total()), (4, packet.len() as u32));
        assert_eq!(pus.fields(&packet).iter().find(|f| f.name == "Time").map(|f| f.len), Some(4));

        let key = MessageKey { direction: Direction::Command, apid: 0x101, code: code(8, 1), item: Some(0x0102) };
        let packet = pus.encode_command(&CommandPacket { key, count: 0, ack: Ack::ALL, data: &[5] }).unwrap();
        assert_eq!((pus.read(&packet).unwrap().key, &packet[11..14]), (key, &[1, 2, 5][..]));
    }
    #[test]
    fn a_failure_code_follows_the_step_if_there_is_one() {
        let pus = Pus { format: PusFormat { step_id: 1, ..PusFormat::DEFAULT } };
        let failure = |subtype, data: &[u8]| {
            let key = MessageKey { direction: Direction::Telemetry, apid: 0x101, code: code(1, subtype), item: None };
            let packet = pus.encode_telemetry(&TelemetryPacket { key, count: 0, time: T, data }).unwrap();
            pus.read_report(&packet, &pus.read(&packet).unwrap()).unwrap().failure
        };
        assert_eq!(failure(6, &[0x19, 1, 0xC0, 0, 2, 0, 9]), Some(9));
        assert_eq!(failure(8, &[0x19, 1, 0xC0, 0, 0, 9]), Some(9));
        assert_eq!(failure(5, &[0x19, 1, 0xC0, 0, 2]), None);
        assert_eq!(failure(8, &[0x19, 1, 0xC0, 0, 7]), Some(7));
    }

    #[test]
    fn a_text_filled_with_zeros_is_read_without_them() {
        let key = MessageKey { direction: Direction::Telemetry, apid: 0x101, code: code(5, 3), item: Some(4) };
        let packet = PUS.encode_telemetry(&TelemetryPacket { key, count: 0, time: T, data: b"Too hot\0\0\0" }).unwrap();
        let event = PUS.read_event(&packet, &PUS.read(&packet).unwrap()).unwrap();
        assert_eq!((event.id, event.text.as_str()), (4, "Too hot"));
    }
}
