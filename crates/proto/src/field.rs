//! What each byte of a packet is for.

use crate::packet::{Direction, PRIMARY_LEN, PrimaryHeader};

/// The purpose of a byte. Everything except `Values` is overhead.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Part {
    /// The CCSDS header that every packet has.
    PrimaryHeader,
    /// The standard's own header, without what is listed below.
    SecondaryHeader,
    /// Says which report, event or function this is.
    Identifier,
    Time,
    /// The data the packet was sent for.
    Values,
    Checksum,
    /// Spare bytes and the unused end of fixed-size texts.
    Padding,
}

impl Part {
    pub const ALL: [Part; 7] = [
        Part::PrimaryHeader,
        Part::SecondaryHeader,
        Part::Identifier,
        Part::Time,
        Part::Values,
        Part::Checksum,
        Part::Padding,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Part::PrimaryHeader => "CCSDS header",
            Part::SecondaryHeader => "Secondary header",
            Part::Identifier => "Identifiers",
            Part::Time => "Time",
            Part::Values => "Values",
            Part::Checksum => "Checksum",
            Part::Padding => "Padding",
        }
    }
}

/// Bytes of a packet by purpose. They always add up to its length.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct PartSizes {
    pub primary: u32,
    pub secondary: u32,
    pub identifier: u32,
    pub time: u32,
    pub values: u32,
    pub checksum: u32,
    pub padding: u32,
}

impl PartSizes {
    pub fn get(&self, part: Part) -> u32 {
        match part {
            Part::PrimaryHeader => self.primary,
            Part::SecondaryHeader => self.secondary,
            Part::Identifier => self.identifier,
            Part::Time => self.time,
            Part::Values => self.values,
            Part::Checksum => self.checksum,
            Part::Padding => self.padding,
        }
    }

    pub fn total(&self) -> u32 {
        Part::ALL.iter().map(|part| self.get(*part)).sum()
    }

    pub fn overhead(&self) -> u32 {
        self.total() - self.values
    }
}

/// One decoded field and the bytes it came from.
#[derive(Clone, PartialEq, Debug)]
pub struct Field {
    /// Heading it is listed under.
    pub group: &'static str,
    pub part: Part,
    pub name: &'static str,
    pub value: String,
    pub start: usize,
    pub len: usize,
    /// Set when the value is an APID, so that a mission can add its name.
    pub apid: Option<u16>,
}

impl Field {
    pub fn covers(&self, byte: usize) -> bool {
        (self.start..self.start + self.len).contains(&byte)
    }
}

/// Collects the fields of one packet.
pub(crate) struct Fields(Vec<Field>);

impl Fields {
    pub fn new() -> Self {
        Fields(Vec::new())
    }

    pub fn add(
        &mut self,
        group: &'static str,
        part: Part,
        name: &'static str,
        value: String,
        start: usize,
        len: usize,
    ) {
        self.0.push(Field { group, part, name, value, start, len, apid: None });
    }

    pub fn add_apid(&mut self, group: &'static str, part: Part, name: &'static str, apid: u16, start: usize) {
        let value = format!("0x{apid:03X}");
        self.0.push(Field { group, part, name, value, start, len: 2, apid: Some(apid) });
    }

    /// The fields every space packet starts with.
    pub fn add_primary(&mut self, header: &PrimaryHeader) {
        let (group, part) = ("Space packet header", Part::PrimaryHeader);
        let direction = match header.direction {
            Direction::Command => "Telecommand",
            Direction::Telemetry => "Telemetry",
        };
        let length = header.length;
        self.add(group, part, "Version", header.version.to_string(), 0, 1);
        self.add(group, part, "Type", direction.into(), 0, 1);
        self.add_apid(group, part, "APID", header.apid, 0);
        self.add(group, part, "Sequence count", header.count.to_string(), 2, 2);
        self.add(group, part, "Data length", format!("{} (packet is {length} bytes)", length - PRIMARY_LEN - 1), 4, 2);
    }

    pub fn finish(self) -> Vec<Field> {
        self.0
    }
}

/// Only the header that all space packets have, for one whose contents are not
/// known. Empty if the bytes are no such packet.
pub fn header_fields(packet: &[u8]) -> Vec<Field> {
    let mut fields = Fields::new();
    if let Some(header) = PrimaryHeader::read(packet).filter(|header| header.length == packet.len()) {
        fields.add_primary(&header);
    }
    fields.finish()
}
