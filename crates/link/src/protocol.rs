//! Messages on the socket between the recorder and the server.
//!
//! Each message is its length (4 bytes), its kind (1 byte) and its contents.
//! Numbers have their lowest byte first. A text or a list of bytes has its
//! length in front.

use std::io::{self, Read, Write};

use crate::interface::{Setup, read_list, write_list};
use crate::record::{Record, RecordKind};

/// Changes when messages change. Both sides have to be the same.
pub const VERSION: u32 = 6;
/// Longest message. Larger ones are a sign of confusion, not of data.
const LONGEST: usize = 64 * 1024 * 1024;

/// From the server to the recorder.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Request {
    /// First message on a connection.
    Hello { version: u32 },
    /// Store this packet and send it. `tag` comes back with the answer.
    Send { tag: u64, bytes: Vec<u8> },
    /// Keep a file with the session.
    Keep { name: String, bytes: Vec<u8> },
    /// Store something that does not cross the link, such as a note.
    Write { kind: RecordKind, bytes: Vec<u8> },
    /// End the session and start a new one, in this folder. An empty name means
    /// the present folder. `tag` comes back with [`Notice::Done`].
    StartNew { tag: u64, folder: String },
    /// End the session and record nothing until [`Request::StartNew`].
    StopRecording { tag: u64 },
}

/// From the recorder to the server.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Notice {
    /// Answers `Hello`, and comes again when a new session starts. Records from
    /// number `next` on will be told here. The ones before are in the database
    /// at `path`.
    Welcome {
        version: u32,
        path: String,
        next: u64,
        /// What the recorder listens on, and where it sends commands.
        links: Vec<Setup>,
    },
    /// New records, in order.
    Records(Vec<Record>),
    /// What became of a packet: the number of its record, or why it was not sent.
    Sent {
        tag: u64,
        result: Result<u64, String>,
    },
    Status(Status),
    /// Whether what was asked for has been done, or why not.
    Done {
        tag: u64,
        result: Result<(), String>,
    },
}

/// How the recorder is doing. Counts are since it started.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Status {
    /// Whether what arrives is being stored.
    pub is_recording: bool,
    /// Nothing is stored because a person wants it so.
    pub is_stopped: bool,
    pub received: u64,
    pub stored: u64,
    /// Lost by the system, or because the disk was too slow.
    pub lost: u64,
    /// From another address than the spacecraft's. They are ignored.
    pub strangers: u64,
}

impl Request {
    pub fn write(&self, to: &mut impl Write) -> io::Result<()> {
        let mut body = Body::default();
        let kind = match self {
            Request::Hello { version } => {
                body.number(u64::from(*version));
                0
            }
            Request::Send { tag, bytes } => {
                body.number(*tag);
                body.bytes(bytes);
                1
            }
            Request::Keep { name, bytes } => {
                body.bytes(name.as_bytes());
                body.bytes(bytes);
                2
            }
            Request::Write { kind, bytes } => {
                body.number(*kind as u64);
                body.bytes(bytes);
                3
            }
            Request::StartNew { tag, folder } => {
                body.number(*tag);
                body.bytes(folder.as_bytes());
                5
            }
            Request::StopRecording { tag } => {
                body.number(*tag);
                6
            }
        };
        to.write_all(&body.finish(kind))
    }

    pub fn read(from: &mut impl Read) -> io::Result<Request> {
        let (kind, body) = read_message(from)?;
        let mut parts = Parts(&body);
        let request = match kind {
            0 => Request::Hello { version: parts.number()? as u32 },
            1 => Request::Send { tag: parts.number()?, bytes: parts.bytes()?.to_vec() },
            2 => Request::Keep { name: parts.text()?, bytes: parts.bytes()?.to_vec() },
            3 => Request::Write { kind: parts.kind()?, bytes: parts.bytes()?.to_vec() },
            5 => Request::StartNew { tag: parts.number()?, folder: parts.text()? },
            6 => Request::StopRecording { tag: parts.number()? },
            _ => return Err(confused()),
        };
        parts.end().map(|()| request)
    }
}

impl Notice {
    /// The message as bytes, so that it can go to several connections.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut body = Body::default();
        let kind = match self {
            Notice::Welcome { version, path, next, links } => {
                body.number(u64::from(*version));
                body.bytes(path.as_bytes());
                body.number(*next);
                write_list(&mut body, links, |body, link| link.write(body));
                0
            }
            Notice::Records(records) => return records_message(records),
            Notice::Sent { tag, result } => {
                body.number(*tag);
                body.number(result.is_ok().into());
                match result {
                    Ok(id) => body.number(*id),
                    Err(why) => body.bytes(why.as_bytes()),
                }
                2
            }
            Notice::Status(status) => {
                body.number(status.is_recording.into());
                body.number(status.is_stopped.into());
                [status.received, status.stored, status.lost, status.strangers].iter().for_each(|n| body.number(*n));
                3
            }
            Notice::Done { tag, result } => {
                body.number(*tag);
                body.number(result.is_ok().into());
                body.bytes(result.as_ref().err().map_or(&[], String::as_bytes));
                4
            }
        };
        body.finish(kind)
    }

    pub fn read(from: &mut impl Read) -> io::Result<Notice> {
        let (kind, body) = read_message(from)?;
        let mut parts = Parts(&body);
        let notice = match kind {
            0 => Notice::Welcome {
                version: parts.number()? as u32,
                path: parts.text()?,
                next: parts.number()?,
                links: read_list(&mut parts, Setup::read)?,
            },
            1 => Notice::Records(parts.records()?),
            2 => {
                let tag = parts.number()?;
                let result = if parts.number()? == 1 { Ok(parts.number()?) } else { Err(parts.text()?) };
                Notice::Sent { tag, result }
            }
            3 => Notice::Status(Status {
                is_recording: parts.number()? == 1,
                is_stopped: parts.number()? == 1,
                received: parts.number()?,
                stored: parts.number()?,
                lost: parts.number()?,
                strangers: parts.number()?,
            }),
            4 => {
                let (tag, is_done, problem) = (parts.number()?, parts.number()? == 1, parts.text()?);
                Notice::Done { tag, result: if is_done { Ok(()) } else { Err(problem) } }
            }
            _ => return Err(confused()),
        };
        parts.end().map(|()| notice)
    }
}

/// [`Notice::Records`] for records that are only borrowed.
pub fn records_message(records: &[Record]) -> Vec<u8> {
    let mut body = Body::default();
    body.records(records);
    body.finish(1)
}

/// The contents of a message while they are put together.
pub(crate) struct Body(Vec<u8>);

impl Default for Body {
    fn default() -> Self {
        // Room for the length and the kind.
        Body(vec![0; HEAD])
    }
}

const HEAD: usize = 5;

impl Body {
    pub fn number(&mut self, number: u64) {
        self.0.extend(number.to_le_bytes());
    }

    pub fn bytes(&mut self, bytes: &[u8]) {
        self.number(bytes.len() as u64);
        self.0.extend_from_slice(bytes);
    }

    pub fn records(&mut self, records: &[Record]) {
        for record in records {
            self.number(record.id);
            self.number(record.t as u64);
            self.number(record.kind as u64);
            self.bytes(&record.bytes);
        }
    }

    pub fn finish(mut self, kind: u8) -> Vec<u8> {
        let length = (self.0.len() - HEAD) as u32;
        let head = length.to_le_bytes().into_iter().chain([kind]);
        self.0.iter_mut().zip(head).for_each(|(byte, new)| *byte = new);
        self.0
    }
}

pub(crate) fn read_message(from: &mut impl Read) -> io::Result<(u8, Vec<u8>)> {
    let mut head = [0; HEAD];
    from.read_exact(&mut head)?;
    let [a, b, c, d, kind] = head;
    let length = u32::from_le_bytes([a, b, c, d]) as usize;
    if length > LONGEST {
        return Err(confused());
    }
    let mut body = vec![0; length];
    from.read_exact(&mut body)?;
    Ok((kind, body))
}

pub(crate) fn confused() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "a message that makes no sense")
}

/// The contents of a message while they are taken apart.
pub(crate) struct Parts<'a>(pub &'a [u8]);

impl<'a> Parts<'a> {
    pub fn number(&mut self) -> io::Result<u64> {
        let (number, rest) = self.0.split_first_chunk().ok_or_else(confused)?;
        self.0 = rest;
        Ok(u64::from_le_bytes(*number))
    }

    pub fn bytes(&mut self) -> io::Result<&'a [u8]> {
        let length = usize::try_from(self.number()?).map_err(|_| confused())?;
        let (bytes, rest) = self.0.split_at_checked(length).ok_or_else(confused)?;
        self.0 = rest;
        Ok(bytes)
    }

    pub fn kind(&mut self) -> io::Result<RecordKind> {
        u8::try_from(self.number()?).ok().and_then(RecordKind::from_number).ok_or_else(confused)
    }

    pub fn text(&mut self) -> io::Result<String> {
        String::from_utf8(self.bytes()?.to_vec()).map_err(|_| confused())
    }

    /// All records up to the end of the message.
    pub fn records(&mut self) -> io::Result<Vec<Record>> {
        let mut records = vec![];
        while !self.0.is_empty() {
            records.push(self.record()?);
        }
        Ok(records)
    }

    fn record(&mut self) -> io::Result<Record> {
        let (id, t, kind) = (self.number()?, self.number()? as i64, self.kind()?);
        Ok(Record { id, t, kind, bytes: self.bytes()?.to_vec() })
    }

    pub fn end(self) -> io::Result<()> {
        if self.0.is_empty() { Ok(()) } else { Err(confused()) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(id: u64) -> Record {
        Record { id, t: -5, kind: RecordKind::Command, bytes: vec![1, 2, 3] }
    }

    #[test]
    fn messages_read_back() {
        let requests = [
            Request::Hello { version: VERSION },
            Request::Send { tag: u64::MAX, bytes: vec![0; 300] },
            Request::Keep { name: "mission.kdl".into(), bytes: vec![] },
            Request::Write { kind: RecordKind::Note, bytes: vec![b'x'] },
            Request::StartNew { tag: 1, folder: "/a b".into() },
            Request::StopRecording { tag: 2 },
        ];
        let mut wire = vec![];
        requests.iter().for_each(|request| request.write(&mut wire).unwrap());
        let mut from = wire.as_slice();
        assert!(requests.iter().all(|request| Request::read(&mut from).unwrap() == *request) && from.is_empty());

        let link = Setup::Udp { spacecraft: "10.0.0.2".into(), tm_port: 1235, tc_port: 1234 };
        let status = Status { is_recording: true, is_stopped: true, received: 9, stored: 8, lost: 1, strangers: 2 };
        for notice in [
            Notice::Welcome { version: 1, path: "/a/b.db".into(), next: 7, links: vec![link] },
            Notice::Records(vec![record(1), record(2)]),
            Notice::Records(vec![]),
            Notice::Sent { tag: 3, result: Ok(4) },
            Notice::Sent { tag: 3, result: Err("no route".into()) },
            Notice::Status(status),
            Notice::Done { tag: 5, result: Ok(()) },
            Notice::Done { tag: 5, result: Err("full".into()) },
        ] {
            assert_eq!(Notice::read(&mut notice.to_bytes().as_slice()).unwrap(), notice);
        }
    }

    #[test]
    fn nonsense_is_an_error_and_never_a_crash() {
        let good = Notice::Records(vec![record(1)]).to_bytes();
        for end in 0..good.len() {
            assert!(Notice::read(&mut &good[..end]).is_err());
        }
        for at in 0..good.len() {
            for change in [1, 0x80, 0xFF] {
                let mut bad = good.clone();
                bad[at] ^= change;
                let _ = Notice::read(&mut bad.as_slice());
                let _ = Request::read(&mut bad.as_slice());
            }
        }
        // A length that would need more memory than there is.
        assert!(Notice::read(&mut [0xFF, 0xFF, 0xFF, 0xFF, 1].as_slice()).is_err());
    }
}
