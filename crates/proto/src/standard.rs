//! What the rest of the app needs from a packet standard.
//!
//! To add a standard: implement [`PacketStandard`] in a file of its own, add it
//! to [`Standard`], and give the mission's messages their numbers in it.

use std::ops::Range;

use crate::field::{Field, PartSizes};
use crate::packet::{MessageKey, PrimaryHeader};
use crate::{cfs, fprime, pus};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Standard {
    #[default]
    Pus,
    Cfs,
    FPrime,
}

impl Standard {
    pub const ALL: [Standard; 3] = [Standard::Pus, Standard::Cfs, Standard::FPrime];

    /// Short name for settings and files.
    pub fn key(self) -> &'static str {
        match self {
            Standard::Pus => "pus",
            Standard::Cfs => "cfs",
            Standard::FPrime => "fprime",
        }
    }

    pub fn from_key(key: &str) -> Option<Standard> {
        Standard::ALL.into_iter().find(|s| s.key() == key)
    }

    pub fn label(self) -> &'static str {
        match self {
            Standard::Pus => "ECSS PUS",
            Standard::Cfs => "NASA cFS",
            Standard::FPrime => "F´",
        }
    }

    /// Packets with the usual settings. A mission can have its own, see
    /// [`Pus`](crate::Pus) and the others.
    pub fn packets(self) -> &'static dyn PacketStandard {
        match self {
            Standard::Pus => &pus::PUS,
            Standard::Cfs => &cfs::CFS,
            Standard::FPrime => &fprime::FPRIME,
        }
    }
}

/// The steps of carrying out a command, in order.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Stage {
    Accepted,
    Started,
    Progress,
    Completed,
}

impl Stage {
    pub const ALL: [Stage; 4] = [Stage::Accepted, Stage::Started, Stage::Progress, Stage::Completed];

    pub fn label(self) -> &'static str {
        match self {
            Stage::Accepted => "Accepted",
            Stage::Started => "Started",
            Stage::Progress => "Progress",
            Stage::Completed => "Completed",
        }
    }
}

/// One value per stage.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Stages<T> {
    accepted: T,
    started: T,
    progress: T,
    completed: T,
}

impl<T> Stages<T> {
    pub fn get(&self, stage: Stage) -> &T {
        match stage {
            Stage::Accepted => &self.accepted,
            Stage::Started => &self.started,
            Stage::Progress => &self.progress,
            Stage::Completed => &self.completed,
        }
    }

    pub fn get_mut(&mut self, stage: Stage) -> &mut T {
        match stage {
            Stage::Accepted => &mut self.accepted,
            Stage::Started => &mut self.started,
            Stage::Progress => &mut self.progress,
            Stage::Completed => &mut self.completed,
        }
    }
}

/// Which success reports a command asks for. Failures of acceptance, start and
/// completion are always reported (ECSS-E-ST-70-41C, 5.4.11.2.2).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Ack(u8);

impl Ack {
    pub const ALL: Ack = Ack(0b1111);
    pub const NONE: Ack = Ack(0);

    /// From the four bits of the packet header.
    pub fn from_bits(bits: u8) -> Ack {
        Ack(bits & 0b1111)
    }

    pub fn bits(self) -> u8 {
        self.0
    }

    fn bit(stage: Stage) -> u8 {
        match stage {
            Stage::Accepted => 8,
            Stage::Started => 4,
            Stage::Progress => 2,
            Stage::Completed => 1,
        }
    }

    pub fn asks(self, stage: Stage) -> bool {
        self.0 & Ack::bit(stage) != 0
    }

    pub fn flip(self, stage: Stage) -> Ack {
        Ack(self.0 ^ Ack::bit(stage))
    }

    pub fn with(self, stage: Stage) -> Ack {
        Ack(self.0 | Ack::bit(stage))
    }

    /// The last report to wait for.
    pub fn last(self) -> Option<Stage> {
        Stage::ALL.into_iter().rev().find(|s| self.asks(*s))
    }
}

/// What a standard can and cannot do. The screens show only what is possible.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Capabilities {
    /// Steps the spacecraft can report.
    pub stages: &'static [Stage],
    /// Each command chooses its success reports.
    pub choose_reports: bool,
    /// Time-tagged commands, kept on board until they are due.
    pub schedule: bool,
    /// Damage to a packet can be told from the packet itself.
    pub command_checksum: bool,
    pub telemetry_checksum: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum MessageKind {
    Command,
    Housekeeping,
    Event,
    /// Tells how a command went.
    CommandReport,
    File,
    /// Fills up a frame. Carries nothing.
    Idle,
    Other,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Integrity {
    Correct,
    Wrong,
    /// The packet has no checksum, so nothing can be said.
    NotChecked,
}

/// A packet, taken apart. Reading it copies nothing.
#[derive(Clone, PartialEq, Debug)]
pub struct Reading {
    pub header: PrimaryHeader,
    pub kind: MessageKind,
    pub key: MessageKey,
    /// When the spacecraft made it.
    pub time: Option<f64>,
    /// Reports a command asks for.
    pub ack: Ack,
    pub integrity: Integrity,
    /// Where the data is, after headers and identifiers.
    pub data: Range<usize>,
    pub sizes: PartSizes,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DecodeError {
    /// The packet ends before its headers do.
    TooShort,
    /// The length field and the number of bytes disagree.
    Length { stated: usize, actual: usize },
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum EncodeError {
    /// More data than a packet can hold.
    TooLong,
    /// The standard has nothing like this.
    NotSupported,
}

pub struct CommandPacket<'a> {
    pub key: MessageKey,
    pub count: u16,
    pub ack: Ack,
    pub data: &'a [u8],
}

pub struct TelemetryPacket<'a> {
    pub key: MessageKey,
    pub count: u16,
    pub time: f64,
    pub data: &'a [u8],
}

/// How a report names the command it is about.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Request {
    /// First four bytes of the command: type, APID and sequence count.
    Packet([u8; 4]),
    /// Only its opcode, so the oldest one waiting is meant.
    Opcode(u32),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct CommandReport {
    pub request: Request,
    pub stage: Stage,
    pub ok: bool,
    /// Why it failed. The mission gives the numbers their meaning.
    pub failure: Option<u16>,
}

/// Why a command did not succeed, where the standard defines the numbers.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Failure {
    /// It was refused or went wrong.
    Refused(String),
    /// The spacecraft lost track of it, so it may or may not have been done.
    Unknown(String),
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Severity {
    Info,
    Low,
    Medium,
    High,
}

impl Severity {
    /// Most severe first.
    pub const ALL: [Severity; 4] = [Severity::High, Severity::Medium, Severity::Low, Severity::Info];

    pub fn label(self) -> &'static str {
        match self {
            Severity::Info => "Info",
            Severity::Low => "Low",
            Severity::Medium => "Medium",
            Severity::High => "High",
        }
    }
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct EventReport {
    pub id: u32,
    /// None where only the mission database knows it.
    pub severity: Option<Severity>,
    /// Name of the app, where the packet gives it instead of the APID.
    pub app: Option<String>,
    /// The severity as the packet calls it, where the standard has names.
    pub native: Option<&'static str>,
    pub text: String,
}

pub trait PacketStandard: Sync {
    fn capabilities(&self) -> Capabilities;

    fn encode_command(&self, packet: &CommandPacket) -> Result<Vec<u8>, EncodeError>;
    fn encode_telemetry(&self, packet: &TelemetryPacket) -> Result<Vec<u8>, EncodeError>;

    /// Takes a packet apart. Fast enough for every packet that arrives.
    fn read(&self, packet: &[u8]) -> Result<Reading, DecodeError>;
    /// Every field in words, for people. Empty if the packet cannot be read.
    fn fields(&self, packet: &[u8]) -> Vec<Field>;

    /// Short name of a message, such as `TM[3,25] SID 1`.
    fn label(&self, key: &MessageKey) -> String;

    /// Tells how a command went. `Err(NotSupported)` if there is no such report.
    fn encode_report(&self, apid: u16, report: &CommandReport, count: u16, time: f64) -> Result<Vec<u8>, EncodeError>;
    fn read_report(&self, packet: &[u8], reading: &Reading) -> Option<CommandReport>;
    /// What the failure in a report means. None where each mission chooses its
    /// own numbers.
    fn failure(&self, _report: &CommandReport) -> Option<Failure> {
        None
    }

    fn encode_event(&self, apid: u16, event: &EventReport, count: u16, time: f64) -> Result<Vec<u8>, EncodeError>;
    fn read_event(&self, packet: &[u8], reading: &Reading) -> Option<EventReport>;

    /// What follows in a packet that carries several reports one after the other,
    /// `used` bytes after the start of this one's data.
    fn following(&self, _packet: &[u8], _reading: &Reading, _used: usize) -> Option<Reading> {
        None
    }

    /// Bytes of the length in front of a text.
    fn text_length_bytes(&self) -> usize {
        2
    }

    /// Reads a text with its length in front. Returns the text and what follows.
    fn text<'a>(&self, data: &'a [u8]) -> Option<(&'a [u8], &'a [u8])> {
        let (length, rest) = data.split_at_checked(self.text_length_bytes())?;
        let length = length.iter().fold(0u64, |length, byte| length << 8 | u64::from(*byte));
        rest.split_at_checked(usize::try_from(length).ok()?)
    }

    /// Writes a text with its length in front.
    fn write_text(&self, text: &str, to: &mut Vec<u8>) {
        let length = (text.len() as u64).to_be_bytes();
        to.extend(length.iter().skip(length.len() - self.text_length_bytes().min(length.len())));
        to.extend(text.bytes());
    }

    /// Wraps a command so that it is kept on board and released at `release`.
    fn encode_schedule(&self, _apid: u16, _release: f64, _command: &[u8], _count: u16) -> Result<Vec<u8>, EncodeError> {
        Err(EncodeError::NotSupported)
    }
    /// Release time and command inside such a wrapper.
    fn read_schedule<'a>(&self, _packet: &'a [u8]) -> Option<(f64, &'a [u8])> {
        None
    }
}

/// Reads the primary header and checks that the packet is complete.
pub(crate) fn read_whole(packet: &[u8]) -> Result<PrimaryHeader, DecodeError> {
    let header = PrimaryHeader::read(packet).ok_or(DecodeError::TooShort)?;
    if header.length != packet.len() {
        return Err(DecodeError::Length { stated: header.length, actual: packet.len() });
    }
    Ok(header)
}

/// Puts a primary header in front of `body`.
pub(crate) fn assemble(mut header: PrimaryHeader, body: &[&[u8]]) -> Result<Vec<u8>, EncodeError> {
    header.length = crate::packet::PRIMARY_LEN + body.iter().map(|b| b.len()).sum::<usize>();
    // The length field has 16 bits, and a packet holds at least one byte.
    if !(7..=65_542).contains(&header.length) {
        return Err(EncodeError::TooLong);
    }
    let mut packet = Vec::with_capacity(header.length);
    packet.extend(header.bytes());
    body.iter().for_each(|b| packet.extend_from_slice(b));
    Ok(packet)
}
