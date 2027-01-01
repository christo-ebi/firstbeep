//! Messages between the server and a screen, on a WebSocket.
//!
//! They have the same form as those between recorder and server, see
//! [`crate::protocol`]. Records pass through unchanged.
//!
//! What is live is pushed. What is older is asked for by the screen, a part at a
//! time, so that it never gets in the way of what is live.

use std::io::{self, Read, Write};

use flate2::Compression;
use flate2::read::DeflateDecoder;
use flate2::write::DeflateEncoder;

use crate::control::{Control, Wish};
use crate::interface::{Interface, read_list, write_list};
use crate::protocol::{Body, Parts, confused, read_message};
use crate::record::Record;

/// Changes when messages change. A screen of another version loads itself anew.
pub const VERSION: u32 = 9;
/// Screens get at most so many records of the present session, and ask for no
/// more at once than [`MOST_IN_A_PART`].
pub const MOST_RECORDS: u64 = 200_000;
pub const MOST_IN_A_PART: u64 = 4_000;
/// A command that took longer from the screen to the server is not sent, in
/// seconds. Nor is one from a screen whose values are older.
pub const TOO_LATE: f64 = 5.0;

/// From a screen to the server.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum FromScreen {
    /// First message. Asks for the records after number `after`, if the session
    /// is still `session`. An empty name means the present one, from the last
    /// hour on. The server may skip some, see [`Welcome::pushed_after`].
    Join {
        version: u32,
        session: String,
        after: u64,
    },
    /// Asks for a past session, from `skip` seconds after its start.
    Open {
        version: u32,
        session: String,
        skip: u64,
    },
    /// A command line to be sent. `tag` comes back with the answer. `at` is when
    /// it was given, by the server's clock, or 0 if it was given to the server
    /// directly.
    Command {
        tag: u64,
        at: i64,
        line: String,
    },
    /// A packet to be sent as it is.
    Raw {
        tag: u64,
        at: i64,
        bytes: Vec<u8>,
    },
    Note {
        bytes: Vec<u8>,
    },
    /// Asks for the packets that start the link to be sent again.
    StartLink,
    /// Asks for a test. An answer with this `tag` comes only if it cannot start.
    RunTest {
        tag: u64,
        at: i64,
        file: String,
        test: String,
    },
    StopTest,
    /// What a person says to a question of the test.
    AnswerTest {
        yes: bool,
    },
    /// Starts, steers or ends a queue, runsheet or procedure, or changes the
    /// alerts. An answer with this `tag` comes only if that is not possible.
    Act {
        tag: u64,
        at: i64,
        action: String,
    },
    /// A line for the log of a test. Only taken from the program that runs it.
    TestLine {
        bytes: Vec<u8>,
    },
    /// Asks for a [`ToScreen::Pong`] with this `stamp`. `taken` tells how many
    /// bytes have arrived on this connection, so that the server notices when
    /// more is on its way than the connection can carry.
    Ping {
        stamp: u64,
        taken: u64,
    },
    /// Asks for older records: those after number `after` up to `until`, but no
    /// more than `count`. [`ToScreen::Older`] is the answer.
    More {
        after: u64,
        until: u64,
        count: u64,
    },
    /// Is about who has control. An answer with this `tag` comes only if it is
    /// not possible.
    Control {
        tag: u64,
        wish: Wish,
    },
}

/// From the server to a screen.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum ToScreen {
    /// Answers `Join` or `Open`.
    Welcome(Welcome),
    /// Records in order, without gaps.
    Records(Vec<Record>),
    /// The packet that an order led to, or why it is not sent. Mostly comes
    /// before the record of the packet.
    Answer { tag: u64, result: Result<Vec<u8>, String> },
    /// How things are. Comes once a second.
    State(State),
    /// The server cannot do what was asked, for example open a session.
    Problem(String),
    /// To the program that runs a test: a person wants it to end.
    StopTest,
    /// To the program that runs a test: what a person says to its question.
    AnswerTest { yes: bool },
    /// What the Bench page shows has changed. This is its file, see [`Welcome`].
    Bench(String),
    /// Someone has changed a runsheet.
    RunsheetsChanged,
    /// All alerts, one a line, as the runner of the core writes them.
    Alerts(String),
    /// Answers `Ping` at once, with the server's clock.
    Pong { stamp: u64, clock: i64 },
    /// Answers `More`. None means that there are no more.
    Older(Vec<Record>),
    /// The connection is too slow for everything, so the next records are those
    /// after this number. What lies between can be asked for.
    Skipped(u64),
    /// Who has control, or who could have it, has changed.
    Control(Control),
    /// What is listened on. Comes once a second. Empty without a recorder.
    Interfaces(Vec<Interface>),
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Welcome {
    pub version: u32,
    /// Name of the session.
    pub session: String,
    /// The mission file.
    pub mission: String,
    /// The file that says what the Bench page shows. Empty if there is none.
    pub bench: String,
    /// The first record to show comes after this number. For a screen that joins
    /// again, it is the last one it has.
    pub shown_after: u64,
    /// Records after this number are pushed. If it is above `shown_after`, what
    /// lies between has to be asked for.
    pub pushed_after: u64,
    /// Number of the last record there is.
    pub last: u64,
    /// The server's clock, in nanoseconds since 1970.
    pub clock: i64,
    /// This screen may send commands at the moment.
    pub can_command: bool,
    /// Who sits here, see [`Control`]. 0 for someone who can never have control.
    pub me: u64,
    /// May take control without asking.
    pub can_take: bool,
    pub control: Control,
    /// Who has signed in, and in which role. Empty if nobody has to.
    pub user: String,
    pub role: String,
    /// A session that is over, not the present one.
    pub is_past: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct State {
    pub clock: i64,
    /// The server is connected to the recorder.
    pub has_recorder: bool,
    /// What arrives is being stored.
    pub is_recording: bool,
    /// Nothing is stored because a person wants it so.
    pub is_stopped: bool,
    /// Datagrams lost since the recorder started.
    pub lost: u64,
    /// Datagrams from other addresses, which are ignored.
    pub strangers: u64,
}

impl FromScreen {
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut body = Body::default();
        let kind = match self {
            FromScreen::Join { version, session, after: number }
            | FromScreen::Open { version, session, skip: number } => {
                body.number((*version).into());
                body.bytes(session.as_bytes());
                body.number(*number);
                u8::from(matches!(self, FromScreen::Open { .. }))
            }
            FromScreen::Command { tag, at, line } => {
                body.number(*tag);
                body.number(*at as u64);
                body.bytes(line.as_bytes());
                2
            }
            FromScreen::Raw { tag, at, bytes } => {
                body.number(*tag);
                body.number(*at as u64);
                body.bytes(bytes);
                3
            }
            FromScreen::Note { bytes } => {
                body.bytes(bytes);
                4
            }
            FromScreen::StartLink => 5,
            FromScreen::RunTest { tag, at, file, test } => {
                body.number(*tag);
                body.number(*at as u64);
                body.bytes(file.as_bytes());
                body.bytes(test.as_bytes());
                6
            }
            FromScreen::StopTest => 7,
            FromScreen::AnswerTest { yes } => {
                body.number((*yes).into());
                8
            }
            FromScreen::TestLine { bytes } => {
                body.bytes(bytes);
                9
            }
            FromScreen::Act { tag, at, action } => {
                body.number(*tag);
                body.number(*at as u64);
                body.bytes(action.as_bytes());
                10
            }
            FromScreen::Ping { stamp, taken } => {
                body.number(*stamp);
                body.number(*taken);
                11
            }
            FromScreen::More { after, until, count } => {
                [after, until, count].iter().for_each(|number| body.number(**number));
                12
            }
            FromScreen::Control { tag, wish } => {
                body.number(*tag);
                wish.write(&mut body);
                13
            }
        };
        body.finish(kind)
    }

    pub fn read(mut bytes: &[u8]) -> io::Result<FromScreen> {
        FromScreen::read_from(&mut bytes)
    }

    pub fn read_from(from: &mut impl io::Read) -> io::Result<FromScreen> {
        let (kind, body) = read_message(from)?;
        let mut parts = Parts(&body);
        let message = match kind {
            0 => FromScreen::Join { version: parts.number()? as u32, session: parts.text()?, after: parts.number()? },
            1 => FromScreen::Open { version: parts.number()? as u32, session: parts.text()?, skip: parts.number()? },
            2 => FromScreen::Command { tag: parts.number()?, at: parts.number()? as i64, line: parts.text()? },
            3 => FromScreen::Raw { tag: parts.number()?, at: parts.number()? as i64, bytes: parts.bytes()?.to_vec() },
            4 => FromScreen::Note { bytes: parts.bytes()?.to_vec() },
            5 => FromScreen::StartLink,
            6 => FromScreen::RunTest {
                tag: parts.number()?,
                at: parts.number()? as i64,
                file: parts.text()?,
                test: parts.text()?,
            },
            7 => FromScreen::StopTest,
            8 => FromScreen::AnswerTest { yes: parts.number()? == 1 },
            9 => FromScreen::TestLine { bytes: parts.bytes()?.to_vec() },
            10 => FromScreen::Act { tag: parts.number()?, at: parts.number()? as i64, action: parts.text()? },
            11 => FromScreen::Ping { stamp: parts.number()?, taken: parts.number()? },
            12 => FromScreen::More { after: parts.number()?, until: parts.number()?, count: parts.number()? },
            13 => FromScreen::Control { tag: parts.number()?, wish: Wish::read(&mut parts)? },
            _ => return Err(confused()),
        };
        parts.end().map(|()| message)
    }
}

impl ToScreen {
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut body = Body::default();
        let kind = match self {
            ToScreen::Welcome(welcome) => {
                body.number(welcome.version.into());
                body.bytes(welcome.session.as_bytes());
                body.bytes(welcome.mission.as_bytes());
                body.bytes(welcome.bench.as_bytes());
                body.number(welcome.shown_after);
                body.number(welcome.pushed_after);
                body.number(welcome.last);
                body.number(welcome.clock as u64);
                body.number(welcome.can_command.into());
                body.number(welcome.me);
                body.number(welcome.can_take.into());
                welcome.control.write(&mut body);
                body.bytes(welcome.user.as_bytes());
                body.bytes(welcome.role.as_bytes());
                body.number(welcome.is_past.into());
                0
            }
            ToScreen::Records(records) => return crate::protocol::records_message(records),
            ToScreen::Answer { tag, result } => {
                body.number(*tag);
                body.number(result.is_ok().into());
                body.bytes(result.as_ref().map_or_else(String::as_bytes, Vec::as_slice));
                2
            }
            ToScreen::State(state) => {
                body.number(state.clock as u64);
                body.number(state.has_recorder.into());
                body.number(state.is_recording.into());
                body.number(state.is_stopped.into());
                body.number(state.lost);
                body.number(state.strangers);
                3
            }
            ToScreen::Problem(text) => {
                body.bytes(text.as_bytes());
                5
            }
            ToScreen::StopTest => 6,
            ToScreen::AnswerTest { yes } => {
                body.number((*yes).into());
                7
            }
            ToScreen::Bench(text) => {
                body.bytes(text.as_bytes());
                8
            }
            ToScreen::RunsheetsChanged => 9,
            ToScreen::Alerts(text) => {
                body.bytes(text.as_bytes());
                10
            }
            ToScreen::Pong { stamp, clock } => {
                body.number(*stamp);
                body.number(*clock as u64);
                11
            }
            ToScreen::Older(records) => {
                body.records(records);
                12
            }
            ToScreen::Skipped(after) => {
                body.number(*after);
                13
            }
            ToScreen::Control(control) => {
                control.write(&mut body);
                14
            }
            ToScreen::Interfaces(interfaces) => {
                write_list(&mut body, interfaces, |body, interface| interface.write(body));
                15
            }
        };
        body.finish(kind)
    }

    pub fn read(mut bytes: &[u8]) -> io::Result<ToScreen> {
        ToScreen::read_from(&mut bytes)
    }

    pub fn read_from(from: &mut impl io::Read) -> io::Result<ToScreen> {
        let (kind, body) = read_message(from)?;
        let mut parts = Parts(&body);
        let message = match kind {
            0 => ToScreen::Welcome(Welcome {
                version: parts.number()? as u32,
                session: parts.text()?,
                mission: parts.text()?,
                bench: parts.text()?,
                shown_after: parts.number()?,
                pushed_after: parts.number()?,
                last: parts.number()?,
                clock: parts.number()? as i64,
                can_command: parts.number()? == 1,
                me: parts.number()?,
                can_take: parts.number()? == 1,
                control: Control::read(&mut parts)?,
                user: parts.text()?,
                role: parts.text()?,
                is_past: parts.number()? == 1,
            }),
            1 => ToScreen::Records(parts.records()?),
            2 => {
                let tag = parts.number()?;
                let result = if parts.number()? == 1 { Ok(parts.bytes()?.to_vec()) } else { Err(parts.text()?) };
                ToScreen::Answer { tag, result }
            }
            3 => ToScreen::State(State {
                clock: parts.number()? as i64,
                has_recorder: parts.number()? == 1,
                is_recording: parts.number()? == 1,
                is_stopped: parts.number()? == 1,
                lost: parts.number()?,
                strangers: parts.number()?,
            }),
            5 => ToScreen::Problem(parts.text()?),
            6 => ToScreen::StopTest,
            7 => ToScreen::AnswerTest { yes: parts.number()? == 1 },
            8 => ToScreen::Bench(parts.text()?),
            9 => ToScreen::RunsheetsChanged,
            10 => ToScreen::Alerts(parts.text()?),
            11 => ToScreen::Pong { stamp: parts.number()?, clock: parts.number()? as i64 },
            12 => ToScreen::Older(parts.records()?),
            13 => ToScreen::Skipped(parts.number()?),
            14 => ToScreen::Control(Control::read(&mut parts)?),
            15 => ToScreen::Interfaces(read_list(&mut parts, Interface::read)?),
            _ => return Err(confused()),
        };
        parts.end().map(|()| message)
    }
}

/// Kind of a message that holds others, compressed.
const PACKED: u8 = 99;
/// What packed messages may hold at most. More is a sign of confusion.
const LONGEST_PACKED: u64 = 64 * 1024 * 1024;

/// Puts messages for a screen into a single one that is smaller. Records shrink
/// to less than a third, because they are much alike.
pub fn pack<'a>(messages: impl IntoIterator<Item = &'a [u8]>) -> io::Result<Vec<u8>> {
    let mut packer = DeflateEncoder::new(vec![], Compression::fast());
    messages.into_iter().try_for_each(|message| packer.write_all(message))?;
    let mut body = Body::default();
    body.bytes(&packer.finish()?);
    Ok(body.finish(PACKED))
}

/// Reads what a screen has got: one message, or all that are packed in it.
pub fn unpack(bytes: &[u8]) -> io::Result<Vec<ToScreen>> {
    // The kind comes after the length.
    if bytes.get(4) != Some(&PACKED) {
        return ToScreen::read(bytes).map(|message| vec![message]);
    }
    let (_, body) = read_message(&mut &*bytes)?;
    let mut parts = Parts(&body);
    let packed = parts.bytes()?;
    parts.end()?;
    let mut plain = vec![];
    let length = DeflateDecoder::new(packed).take(LONGEST_PACKED + 1).read_to_end(&mut plain)?;
    if length as u64 > LONGEST_PACKED {
        return Err(confused());
    }
    let mut left = plain.as_slice();
    let mut messages = vec![];
    while !left.is_empty() {
        messages.push(ToScreen::read_from(&mut left)?);
    }
    Ok(messages)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::control::Person;
    use crate::interface::{Network, Setup};
    use crate::record::RecordKind;

    #[test]
    fn messages_read_back_and_nonsense_is_an_error() {
        let from = [
            FromScreen::Join { version: 1, session: "a.db".into(), after: 9 },
            FromScreen::Open { version: 1, session: "b.db".into(), skip: 60 },
            FromScreen::Command { tag: 7, at: 1, line: "EPS.PING".into() },
            FromScreen::Raw { tag: 8, at: -1, bytes: vec![1, 2] },
            FromScreen::Note { bytes: vec![] },
            FromScreen::StartLink,
            FromScreen::RunTest { tag: 9, at: 2, file: "a.star".into(), test: "test_a".into() },
            FromScreen::StopTest,
            FromScreen::AnswerTest { yes: true },
            FromScreen::TestLine { bytes: vec![4] },
            FromScreen::Act { tag: 3, at: 3, action: "stop".into() },
            FromScreen::Ping { stamp: 1, taken: 2 },
            FromScreen::More { after: 1, until: 2, count: 3 },
            FromScreen::Control { tag: 1, wish: Wish::CallMe("Ann".into()) },
            FromScreen::Control { tag: 2, wish: Wish::Ask },
            FromScreen::Control { tag: 2, wish: Wish::Withdraw },
            FromScreen::Control { tag: 2, wish: Wish::Take },
            FromScreen::Control { tag: 3, wish: Wish::Give(7) },
            FromScreen::Control { tag: 4, wish: Wish::Refuse(7) },
        ];
        for message in &from {
            let bytes = message.to_bytes();
            assert_eq!(FromScreen::read(&bytes).unwrap(), *message);
            assert!((0..bytes.len()).all(|end| FromScreen::read(&bytes[..end]).is_err()));
        }
        let people = [(7, "Ann"), (8, "Ben")]
            .map(|(id, name)| Person { id, name: name.into(), is_there: id == 7, asks: id == 8 })
            .to_vec();
        let control = Control { holder: 7, people };
        let welcome = Welcome {
            version: 1,
            session: "a.db".into(),
            mission: "mission \"A\"".into(),
            bench: "show".into(),
            shown_after: 3,
            pushed_after: 4,
            last: 5,
            clock: -1,
            can_command: true,
            me: 7,
            can_take: true,
            control: control.clone(),
            user: "ann".into(),
            role: "operator".into(),
            is_past: false,
        };
        let udp = |tm_port| Setup::Udp { spacecraft: "10.0.0.2".into(), tm_port, tc_port: 9 };
        let interface = Interface {
            setup: udp(1),
            networks: vec![Network { name: "eth0".into(), address: "10.0.0.1".into(), leads_there: true }],
            received: 1,
            lost: 2,
            strangers: 3,
            heard: 4,
            wanted: Some(udp(2)),
        };
        let record = Record { id: 1, t: 2, kind: RecordKind::Note, bytes: vec![3] };
        let state =
            State { clock: 1, has_recorder: true, is_recording: false, is_stopped: true, lost: 3, strangers: 4 };
        for message in [
            ToScreen::Welcome(welcome),
            ToScreen::Records(vec![record]),
            ToScreen::Answer { tag: 1, result: Ok(vec![9]) },
            ToScreen::Answer { tag: 1, result: Err("no".into()) },
            ToScreen::State(state),
            ToScreen::Pong { stamp: 1, clock: -2 },
            ToScreen::Older(vec![]),
            ToScreen::Skipped(9),
            ToScreen::Control(control),
            ToScreen::Interfaces(vec![interface.clone(), Interface { wanted: None, ..interface }]),
            ToScreen::Problem("gone".into()),
            ToScreen::StopTest,
            ToScreen::AnswerTest { yes: true },
            ToScreen::Bench("show".into()),
            ToScreen::RunsheetsChanged,
            ToScreen::Alerts("EPS.BUS_V < 27".into()),
        ] {
            let bytes = message.to_bytes();
            assert_eq!(ToScreen::read(&bytes).unwrap(), message);
            assert!((0..bytes.len()).all(|end| ToScreen::read(&bytes[..end]).is_err()));
        }
    }

    #[test]
    fn packed_messages_are_smaller_and_read_back() {
        let record = |id| Record { id, t: 2, kind: RecordKind::Telemetry, bytes: vec![7; 40] };
        let all = [ToScreen::Records((1..500).map(record).collect()), ToScreen::Skipped(3)];
        let plain: Vec<Vec<u8>> = all.iter().map(ToScreen::to_bytes).collect();
        let packed = pack(plain.iter().map(Vec::as_slice)).unwrap();
        assert!(packed.len() * 3 < plain.iter().map(Vec::len).sum());
        assert_eq!(unpack(&packed).unwrap(), all);
        assert_eq!(unpack(&plain[1]).unwrap(), all[1..]);
        for at in 0..packed.len() {
            let _ = unpack(&packed[..at]);
            let mut bad = packed.clone();
            bad[at] ^= 0x41;
            let _ = unpack(&bad);
        }
    }
}
