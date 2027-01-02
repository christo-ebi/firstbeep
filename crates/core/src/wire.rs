//! Commands and reports as packets, and back.

use firstbeep_proto::{
    CommandPacket, DecodeError, Direction, EncodeError, EventReport, Field, Integrity, MessageKind, Part, Reading,
    Standard, header_fields,
};

use crate::format;
use crate::language::CommandRequest;
use crate::mission::messages::{self, app_of, command_key, command_prefix, is_apid_of_app, report_of};
use crate::mission::{App, ArgDef, ArgKind, Command, Contents, Param, Report, Slot, event_text, mission, packets};

fn explain(error: EncodeError) -> String {
    match error {
        EncodeError::TooLong => "The packet would be too long".into(),
        EncodeError::NotSupported => "The packet standard in use has no such command".into(),
    }
}

/// The command as a packet, without its time tag.
pub fn encode_command(request: &CommandRequest, count: u16) -> Result<Vec<u8>, String> {
    let mut data = command_prefix(request.command).to_vec();
    for (arg, value) in request.command.args.iter().zip(&request.args) {
        encode_arg(arg, value, &mut data)?;
    }
    let packet = CommandPacket { key: command_key(request.command), count, ack: request.ack, data: &data };
    packets().encode_command(&packet).map_err(explain)
}

fn encode_arg(arg: &ArgDef, value: &str, data: &mut Vec<u8>) -> Result<(), String> {
    let wrong = || format!("{} cannot be {value}", arg.name);
    let number = match arg.kind {
        ArgKind::Choice { options, numbers } => {
            let position = options.iter().position(|o| *o == value).ok_or_else(wrong)?;
            numbers.get(position).map_or(position as f64, |n| *n as f64)
        }
        ArgKind::Whole { .. } if arg.encoding.is_whole_number() => {
            arg.encoding.write_whole(value.parse().map_err(|_| wrong())?, data, data.len() * 8);
            return Ok(());
        }
        ArgKind::Number { .. } | ArgKind::Whole { .. } => value.parse().map_err(|_| wrong())?,
        ArgKind::Text { is_sized: true, .. } => {
            packets().write_text(value, data);
            return Ok(());
        }
        ArgKind::Text { bytes, .. } => {
            let end = data.len() + usize::from(bytes);
            data.extend(value.bytes().take(usize::from(bytes)));
            data.resize(end, 0);
            return Ok(());
        }
    };
    arg.encoding.write(number, data, data.len() * 8);
    Ok(())
}

/// Wraps a command for the on-board scheduler.
pub fn encode_schedule(release: f64, command: &[u8], count: u16) -> Result<Vec<u8>, String> {
    let scheduler = mission().scheduler.ok_or("This mission has no on-board schedule")?;
    packets().encode_schedule(scheduler.apid, release, command, count).map_err(explain)
}

/// Exactly what will be sent. A time-tagged command uses `count` for itself and
/// the next one for the packet around it.
pub fn encode_for_link(request: &CommandRequest, count: u16, now: f64) -> Result<Vec<u8>, String> {
    let command = encode_command(request, count)?;
    match request.at {
        None => Ok(command),
        Some(when) => encode_schedule(when.resolve(now)?, &command, count + 1),
    }
}

/// The command of the mission database that a packet stands for, if there is
/// one and its arguments are valid.
pub fn decode_command(packet: &[u8]) -> Option<CommandRequest> {
    let reading = packets().read(packet).ok()?;
    let data = packet.get(reading.data.clone())?;
    let command = Command::offered().find(|c| command_key(*c) == reading.key)?;
    let mut rest = data.strip_prefix(command_prefix(command))?;
    let mut args = vec![];
    for arg in command.args {
        let (value, after) = decode_arg(arg, rest)?;
        args.push(arg.check(&value).ok()?);
        rest = after;
    }
    let ack = reading.ack;
    rest.is_empty().then_some(CommandRequest { command, args, ack, at: None })
}

fn decode_arg<'a>(arg: &ArgDef, data: &'a [u8]) -> Option<(String, &'a [u8])> {
    if let ArgKind::Text { is_sized: true, .. } = arg.kind {
        let (text, rest) = packets().text(data)?;
        return Some((String::from_utf8(text.to_vec()).ok()?, rest));
    }
    if let ArgKind::Text { bytes, .. } = arg.kind {
        let (text, rest) = data.split_at_checked(bytes.into())?;
        let text = text.split(|byte| *byte == 0).next().unwrap_or_default();
        return Some((String::from_utf8(text.to_vec()).ok()?, rest));
    }
    let number = arg.encoding.read(data, 0)?;
    let value = match arg.kind {
        ArgKind::Choice { options, numbers } => {
            let position = if numbers.is_empty() {
                (number >= 0.0).then_some(number as usize)
            } else {
                numbers.iter().position(|n| *n as f64 == number)
            };
            options.get(position?)?.to_string()
        }
        _ => arg.encoding.read_whole(data, 0).map_or_else(|| number.to_string(), |whole| whole.to_string()),
    };
    Some((value, data.get(usize::from(arg.encoding.bits / 8)..)?))
}

/// One value in a housekeeping report.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct ReportValue {
    pub param: Param,
    /// The report it stands in. Others can carry it too.
    pub report: Report,
    pub value: f64,
    /// The same with all its digits, if it is a whole number.
    pub whole: Option<i128>,
    /// Its first byte in the packet, and how many it touches.
    pub at: usize,
    pub len: usize,
}

impl ReportValue {
    pub fn covers(&self, byte: usize) -> bool {
        (self.at..self.at + self.len).contains(&byte)
    }
}

/// The reports in a packet. There is usually one, but F´ puts many channels into
/// a packet. The list ends early at one that is not in the mission file, because
/// its length is not known.
pub fn reports_in(packet: &[u8], reading: &Reading) -> Vec<(Report, Reading)> {
    let mut found = vec![];
    let mut next = Some(reading.clone());
    while let Some(reading) = next {
        let Some(report) = report_of(&reading.key) else { break };
        let data = packet.get(messages::values_start(&reading)..reading.data.end).unwrap_or_default();
        next = report.length_in(data).and_then(|used| packets().following(packet, &reading, used));
        found.push((report, reading));
    }
    found
}

/// The values in a housekeeping report. Empty for any other packet.
pub fn report_values(packet: &[u8], reading: &Reading) -> Vec<ReportValue> {
    let mut found = vec![];
    for (report, reading) in reports_in(packet, reading) {
        let Contents::Values { slots, .. } = report.contents else { continue };
        let start = messages::values_start(&reading);
        let Some(values) = packet.get(start..reading.data.end) else { continue };
        let read = |slot: &Slot| {
            let (param, bit) = (slot.param, slot.bit as usize);
            let value = param.from_packet(param.encoding.read(values, bit)?);
            let (first, end) = (bit / 8, (bit + usize::from(param.encoding.bits)).div_ceil(8));
            let whole = param.encoding.read_whole(values, bit);
            Some(ReportValue { param, report, value, whole, at: start + first, len: end - first })
        };
        found.extend(slots.iter().filter_map(read));
    }
    found
}

/// The event in a packet, with the text that the mission file gives it.
pub fn read_event(packet: &[u8], reading: &Reading) -> Option<EventReport> {
    let mut event = packets().read_event(packet, reading)?;
    let defined = mission().event(app_of(&reading.key), event.id);
    if let Some((format, args)) = defined.and_then(|defined| defined.text) {
        event.text = event_text::fill(format, args, packet.get(reading.data.clone()).unwrap_or_default());
    } else if mission().standard == Standard::Pus {
        event.text = named(defined.map(|defined| defined.name), &event, packet.get(reading.data.clone())?);
    }
    Some(event)
}

/// What an event says. PUS leaves it open what follows the number: a text, other data, or
/// nothing. So the name from the mission file is there in any case, or else the number.
fn named(name: Option<&str>, event: &EventReport, data: &[u8]) -> String {
    let is_text = !event.text.is_empty()
        && std::str::from_utf8(data).is_ok()
        && !event.text.contains(|c: char| c.is_control() && c != '\n');
    let name = name.map_or_else(|| format!("Event {}", event.id), str::to_string);
    match (is_text, data.is_empty()) {
        // Texts say it themselves. A number alone would only be in the way.
        (true, _) if name.starts_with("Event ") || event.text.contains(&name) => event.text.clone(),
        (true, _) => format!("{name}: {}", event.text),
        (false, true) => name,
        (false, false) => format!("{name}, with data {}", format::hex(data)),
    }
}

/// The values of a report, as the spacecraft builds them.
pub fn encode_values(slots: &[Slot], value: impl Fn(Param) -> f64) -> Vec<u8> {
    let mut bytes = vec![];
    for slot in slots {
        slot.param.encoding.write(slot.param.to_packet(value(slot.param)), &mut bytes, slot.bit as usize);
    }
    bytes
}

/// Every field of a packet in words, with the names of this mission.
pub fn fields(packet: &[u8]) -> Vec<Field> {
    let reading = packets().read(packet);
    if messages::is_foreign(packet) && reading.as_ref().map_or(true, |r| r.integrity == Integrity::Wrong) {
        return header_fields(packet);
    }
    let mut fields = packets().fields(packet);
    let Ok(reading) = reading else { return fields };
    for field in fields.iter_mut().filter(|_| is_apid_of_app(reading.key.direction)) {
        if let Some(apid) = field.apid {
            let app = App::all().find(|a| a.apid == apid);
            field.value = format!("{} ({})", field.value, app.map_or("unknown".into(), App::label));
        }
    }
    let values = report_values(packet, &reading).into_iter().map(|v| Field {
        group: "Values",
        part: Part::Values,
        name: v.param.name,
        value: v.param.text(v.value),
        start: v.at,
        len: v.len,
        apid: None,
    });
    // The checksum stays last, as in the packet.
    let at = fields.iter().rposition(|f| f.part != Part::Checksum).map_or(0, |i| i + 1);
    fields.splice(at..at, values);
    fields
}

/// What a pasted packet turned out to be.
#[derive(Clone, PartialEq, Debug)]
pub struct RawPacket {
    pub bytes: Vec<u8>,
    pub direction: Direction,
    pub app: Option<App>,
    pub integrity: Integrity,
    pub request: Option<CommandRequest>,
    /// For a time-tagged command: when it is due, and the command inside.
    pub scheduled: Option<(f64, CommandRequest)>,
}

impl RawPacket {
    /// Reads hex bytes, with or without spaces, commas and 0x.
    pub fn from_hex(text: &str) -> Result<RawPacket, String> {
        RawPacket::from_bytes(format::read_hex(text)?)
    }

    pub fn from_bytes(bytes: Vec<u8>) -> Result<RawPacket, String> {
        let reading = packets().read(&bytes).map_err(|e| match e {
            DecodeError::TooShort => format!("{} bytes is too short for a packet", bytes.len()),
            DecodeError::Length { stated, actual } => {
                format!("The length field says {stated} bytes, but there are {actual}")
            }
        })?;
        let is_command = reading.kind == MessageKind::Command;
        let app = app_of(&reading.key);
        let scheduled = packets()
            .read_schedule(&bytes)
            .filter(|_| is_command && app.is_some() && app == mission().scheduler)
            .and_then(|(release, inner)| Some((release, whole_command(inner)?)));
        Ok(RawPacket {
            direction: reading.header.direction,
            app,
            integrity: reading.integrity,
            request: if is_command { decode_command(&bytes) } else { None },
            scheduled,
            bytes,
        })
    }

    /// Telemetry can only be decoded. A wrong checksum may be sent on purpose,
    /// to test how the subsystem handles it.
    pub fn sendable(&self) -> bool {
        self.direction == Direction::Command && self.app.is_some()
    }

    pub fn summary(&self) -> String {
        let what = match (&self.scheduled, &self.request, self.direction) {
            (Some((release, request)), _, _) => {
                format!("Schedules {} for {} UTC", request.text(), format::stamp(*release))
            }
            (_, Some(request), _) => request.text(),
            (_, None, Direction::Command) => "Telecommand not in the database".into(),
            (_, None, Direction::Telemetry) => "Telemetry, decode only".into(),
        };
        let unknown = if self.app.is_none() { ". Unknown app" } else { "" };
        let checksum = match self.integrity {
            Integrity::Correct => ". Checksum correct",
            Integrity::Wrong => ". Checksum wrong",
            Integrity::NotChecked => ". Has no checksum, so damage cannot be seen",
        };
        format!("{what}{unknown}{checksum}")
    }
}

fn whole_command(packet: &[u8]) -> Option<CommandRequest> {
    let reading = packets().read(packet).ok()?;
    (reading.integrity != Integrity::Wrong).then(|| decode_command(packet)).flatten()
}

#[cfg(test)]
mod tests {
    use firstbeep_proto::{Ack, Stage, Standard};

    use super::*;
    use crate::language::parse;
    use crate::mission::use_standard;

    const NOW: f64 = 1_798_588_800.0; // 2026-12-30, midnight UTC

    fn hex(packet: &[u8]) -> String {
        format::hex(packet)
    }

    #[test]
    fn every_command_reads_back_in_every_standard() {
        for standard in Standard::ALL {
            use_standard(standard);
            for command in Command::offered() {
                let args = command.args.iter().map(|a| a.default.to_string()).collect();
                let mut request = CommandRequest::new(command, args);
                let mut packet = encode_command(&request, 42).unwrap();
                request.ack = packets().read(&packet).unwrap().ack;
                assert_eq!(decode_command(&packet), Some(request), "{standard:?} {command:?}");
                let raw = RawPacket::from_hex(&hex(&packet)).unwrap();
                assert!(raw.sendable() && raw.request.is_some() && raw.integrity != Integrity::Wrong);
                *packet.last_mut().unwrap() ^= 1;
                let damaged = RawPacket::from_hex(&hex(&packet)).unwrap();
                let checked = packets().capabilities().command_checksum;
                assert_eq!(damaged.integrity == Integrity::Wrong, checked);
            }
        }
    }

    #[test]
    fn a_time_tagged_command_travels_whole_inside_another() {
        let request = parse("EPS.SET_HEATER state=ON ack=none at=2026-12-30T12:30:00").unwrap();
        let packet = encode_for_link(&request, 7, NOW).unwrap();
        let raw = RawPacket::from_hex(&hex(&packet)).unwrap();
        let (release, inner) = raw.scheduled.clone().unwrap();
        assert_eq!((release, inner.text().as_str()), (NOW + 45_000.0, "EPS.SET_HEATER state=ON ack=none"));
        assert!(raw.summary().starts_with("Schedules EPS.SET_HEATER state=ON ack=none for 2026-12-30T12:30:00"));
        assert!(encode_for_link(&parse("OBC.PING at=+1s").unwrap(), 1, NOW).is_err());
    }

    #[test]
    fn acknowledgement_survives_the_link() {
        for text in ["all", "none", "accept", "complete", "accept,complete"] {
            let request = parse(&format!("OBC.PING ack={text}")).unwrap();
            let packet = encode_command(&request, 1).unwrap();
            assert_eq!(decode_command(&packet).unwrap().ack, request.ack);
        }
        assert!(Ack::ALL.asks(Stage::Progress));
    }

    #[test]
    fn hostile_text_is_refused_with_a_reason() {
        for (text, reason) in [
            ("zz", "hex digit"),
            ("1", "Odd number"),
            ("", "Paste the packet"),
            ("19 01 C0", "too short"),
            ("19 01 C0 33 00 09 2F 08 01 00 01 01 00 FB 08", "length field"),
        ] {
            assert!(RawPacket::from_hex(text).unwrap_err().contains(reason), "{text}");
        }
    }

    #[test]
    fn fields_name_the_app_and_every_value() {
        let packet = encode_command(&parse("EPS.SET_HEATER state=ON").unwrap(), 1).unwrap();
        assert!(fields(&packet).iter().any(|f| f.value == "0x101 (EPS PCU)"));
    }
}
