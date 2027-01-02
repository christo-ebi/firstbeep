//! Talks to one screen, from its first message to its last.
//!
//! What is live is pushed, and always comes first. What is older is only sent
//! when the screen asks for it, see `listen`.

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use axum::extract::ws::{Message, WebSocket};
use firstbeep_core::mission::folder::BENCH;
use firstbeep_link::control::Control;
use firstbeep_link::folder::name_of;
use firstbeep_link::protocol::records_message;
use firstbeep_link::record::now;
use firstbeep_link::web::{FromScreen, MOST_RECORDS, ToScreen, VERSION, Welcome, pack};
use firstbeep_link::{Reader, Record};
use futures_util::StreamExt;
use futures_util::stream::SplitStream;
use tokio::sync::{mpsc, watch};
use tokio::task::JoinSet;

use crate::access::{Access, Visitor};
use crate::control;
use crate::hub::{self, Hub, Seat};
use crate::listen::Listener;
use crate::pipe::{Gone, Pipe};
use crate::sessions;

type Step = Result<(), Gone>;

const SECOND: i64 = 1_000_000_000;
const HOUR: i64 = 3_600 * SECOND;
/// A screen that joins gets what is older than this only when it asks, and no
/// more records than these. So live values are there soon.
const RECENT: i64 = 120 * SECOND;
const FEW: u64 = 2_000;
/// So many of them go into one message. The screen sees that something comes.
const TOGETHER: usize = 250;
/// If the connection was full for so long, it is no use to send what has waited:
/// it goes on with what is live.
const SKIP_AFTER: Duration = Duration::from_secs(20);
const SKIP_TO: i64 = 5 * SECOND;
/// As much as a screen can hold, and as the cards look back.
const LONGEST_VIEW: i64 = 4 * HOUR;
const NO_SESSION: &str = "The recorder is not running yet";
const NOT_OPENED: &str = "The session cannot be opened";

/// Who is at the screen, and where to ask whether they still may be.
#[derive(Clone)]
pub struct Guest {
    pub access: Arc<Access>,
    pub visitor: Visitor,
    /// What to call the device, if nobody signs in.
    pub device: &'static str,
}

/// Goes on until the screen leaves, or whoever sits there may not be here any
/// more. Then the screen joins again or asks to sign in.
pub async fn talk(socket: WebSocket, hub: Arc<Hub>, guest: Guest) {
    let (sink, stream) = socket.split();
    let mut pipe = Pipe::new(sink);
    tokio::select! {
        () = converse(&mut pipe, stream, &hub, &guest) => {}
        () = guest.access.until_changed(&guest.visitor) => {}
    }
    // A screen that takes nothing any more must not keep this waiting.
    let _ = tokio::time::timeout(Duration::from_secs(1), pipe.close()).await;
}

async fn converse(pipe: &mut Pipe, mut stream: SplitStream<WebSocket>, hub: &Arc<Hub>, guest: &Guest) {
    let first = tokio::time::timeout(Duration::from_secs(10), stream.next()).await;
    let Ok(Some(Ok(Message::Binary(bytes)))) = first else { return };
    let _ = match FromScreen::read(&bytes) {
        Ok(FromScreen::Join { version: VERSION, session, after }) => {
            live(pipe, stream, hub, guest, &session, after).await
        }
        Ok(FromScreen::Open { version: VERSION, session, skip }) => {
            past(pipe, stream, hub, guest, &session, skip).await
        }
        Ok(FromScreen::Join { .. } | FromScreen::Open { .. }) => {
            tell(pipe, &ToScreen::Problem("The page is of another version. Reload it".into())).await
        }
        _ => Err(Gone),
    };
}

async fn tell(pipe: &mut Pipe, message: &ToScreen) -> Step {
    pipe.send(message.to_bytes().into()).await
}

/// The mission file is long, and shrinks to a quarter.
async fn greet(pipe: &mut Pipe, welcome: Welcome) -> Step {
    let packed = pack([ToScreen::Welcome(welcome).to_bytes().as_slice()]).map_err(|_| Gone)?;
    pipe.send(packed.into()).await
}

/// What the listening side has for the screen. It ends when this is dropped.
struct Ear {
    answers: mpsc::Receiver<hub::Message>,
    taken: watch::Receiver<u64>,
    _listening: JoinSet<()>,
}

fn listen(stream: SplitStream<WebSocket>, hub: &Arc<Hub>, guest: &Guest, session: PathBuf, is_past: bool) -> Ear {
    let (answers, to_tell) = mpsc::channel(64);
    let (taken, has_taken) = watch::channel(0);
    let listener = Listener { stream, hub: hub.clone(), guest: guest.clone(), session, is_past, answers, taken };
    let mut listening = JoinSet::new();
    listening.spawn(listener.listen());
    Ear { answers: to_tell, taken: has_taken, _listening: listening }
}

/// The present session: the last moments, then everything as it comes.
async fn live(
    pipe: &mut Pipe,
    stream: SplitStream<WebSocket>,
    hub: &Arc<Hub>,
    guest: &Guest,
    session: &str,
    after: u64,
) -> Step {
    // Taken first, so that nothing falls between reading and listening.
    let Some(seat) = hub.join() else {
        return tell(pipe, &ToScreen::Problem(NO_SESSION.into())).await;
    };
    let _control = hub.sit_down(&guest.visitor, guest.device);
    let name = name_of(&seat.session);
    let Ok(reader) = Reader::open(&seat.session) else {
        return tell(pipe, &ToScreen::Problem(NOT_OPENED.into())).await;
    };
    let shown_after = if session == name && after <= seat.last {
        after
    } else {
        let oldest = reader.id_before(now() - LONGEST_VIEW).unwrap_or(seat.last);
        oldest.max(seat.last.saturating_sub(MOST_RECORDS))
    };
    let pushed_after =
        if seat.last - shown_after <= FEW { shown_after } else { recent(&reader, seat.last, RECENT).max(shown_after) };
    let welcome = Welcome {
        version: VERSION,
        session: name,
        mission: hub.mission_text.clone(),
        bench: hub.bench().clone(),
        shown_after,
        pushed_after,
        // The last ones are not there if they could not be stored, or should not.
        last: reader.bounds().map_or(0, |(_, stored)| stored.min(seat.last)),
        clock: now(),
        can_command: guest.visitor.may_command() && hub.control.is_with(&guest.visitor),
        me: control::Desk::id(&guest.visitor),
        can_take: guest.visitor.may_take_control(),
        control: hub.control.state(),
        user: guest.visitor.name.clone(),
        role: guest.visitor.role_name().into(),
        is_past: false,
    };
    greet(pipe, welcome).await?;
    let mut first = in_parts(reader, pushed_after, seat.last).await?;
    first.push_back(ToScreen::Alerts(hub.desk.alerts()).to_bytes().into());
    first.push_back(ToScreen::Interfaces(hub.interfaces()).to_bytes().into());
    first.push_back(ToScreen::State(hub.state()).to_bytes().into());
    let ear = listen(stream, hub, guest, seat.session.clone(), false);
    follow(pipe, ear, hub, seat, first).await
}

/// The number before the records of the last moments.
fn recent(reader: &Reader, last: u64, time: i64) -> u64 {
    reader.id_before(now() - time).unwrap_or(last).min(last).max(last.saturating_sub(FEW))
}

/// The few records after one number up to another, as messages.
async fn in_parts(reader: Reader, after: u64, last: u64) -> Result<VecDeque<hub::Message>, Gone> {
    // Reading waits for the disk, which must not hold up other screens.
    let read = tokio::task::spawn_blocking(move || reader.records(after, FEW as usize));
    let mut records: Vec<Record> = read.await.map_err(|_| Gone)?.map_err(|_| Gone)?;
    records.retain(|record| record.id <= last);
    let parts = records.chunks(TOGETHER).map(|part| pack([records_message(part).as_slice()]).map(Into::into));
    parts.collect::<Result<_, _>>().map_err(|_| Gone)
}

/// Passes on everything as it comes. What does not fit through waits, and then
/// goes out together.
async fn follow(
    pipe: &mut Pipe,
    mut ear: Ear,
    hub: &Arc<Hub>,
    mut seat: Seat,
    mut first: VecDeque<hub::Message>,
) -> Step {
    let mut full_since: Option<Instant> = None;
    loop {
        let is_full = pipe.is_full();
        if is_full {
            full_since.get_or_insert_with(Instant::now);
        } else if full_since.take().is_some_and(|since| since.elapsed() > SKIP_AFTER) {
            (seat, first) = skip(pipe, hub, &seat.session).await?;
        }
        // Answers first: a screen has to know its packet before it arrives.
        tokio::select! {
            biased;
            answer = ear.answers.recv() => match answer {
                Some(answer) => pipe.send(answer).await?,
                None => return Ok(()),
            },
            changed = ear.taken.changed() => {
                changed.map_err(|_| Gone)?;
                let taken = *ear.taken.borrow_and_update();
                pipe.arrived(taken);
            }
            () = std::future::ready(()), if !is_full && !first.is_empty() => {
                if let Some(message) = first.pop_front() {
                    pipe.send(message).await?;
                }
            }
            message = seat.messages.recv(), if !is_full => {
                // Too slow, or another session. It joins again.
                let Some(message) = message else { return Ok(()) };
                let mut all = vec![message];
                while let Ok(more) = seat.messages.try_recv() {
                    all.push(more);
                }
                pipe.send_all(all).await?;
            }
        }
    }
}

/// Leaves out what has waited, and starts again with what is live.
async fn skip(pipe: &mut Pipe, hub: &Arc<Hub>, session: &PathBuf) -> Result<(Seat, VecDeque<hub::Message>), Gone> {
    let seat = hub.join().filter(|seat| seat.session == *session).ok_or(Gone)?;
    let reader = Reader::open(&seat.session).map_err(|_| Gone)?;
    let after = recent(&reader, seat.last, SKIP_TO);
    tell(pipe, &ToScreen::Skipped(after)).await?;
    let mut first = in_parts(reader, after, seat.last).await?;
    // This may have been among what is left out.
    let bench = ToScreen::Bench(hub.bench().clone());
    let rest = [
        bench,
        ToScreen::Control(hub.control.state()),
        ToScreen::RunsheetsChanged,
        ToScreen::Alerts(hub.desk.alerts()),
        ToScreen::State(hub.state()),
    ];
    first.extend(rest.iter().map(|message| message.to_bytes().into()));
    Ok((seat, first))
}

/// A session that is over, or a part of it. The screen asks for its records.
async fn past(
    pipe: &mut Pipe,
    stream: SplitStream<WebSocket>,
    hub: &Arc<Hub>,
    guest: &Guest,
    name: &str,
    skip: u64,
) -> Step {
    let opened = sessions::find(&hub.folder(), name).and_then(|path| Some((Reader::open(&path).ok()?, path)));
    let Some((reader, path)) = opened else {
        return tell(pipe, &ToScreen::Problem(format!("There is no recording \"{name}\""))).await;
    };
    let Some((after, end, start)) = part(&reader, skip) else {
        return tell(pipe, &ToScreen::Problem("There is nothing in this part of the recording".into())).await;
    };
    println!("Showing {name} from {}", sessions::stamp(start));
    let welcome = Welcome {
        version: VERSION,
        session: name.into(),
        mission: kept(&reader, "mission.kdl").unwrap_or_else(|| hub.mission_text.clone()),
        bench: kept(&reader, BENCH).unwrap_or_default(),
        shown_after: after,
        pushed_after: end,
        last: end,
        clock: now(),
        can_command: false,
        me: 0,
        can_take: false,
        control: Control::default(),
        user: guest.visitor.name.clone(),
        role: guest.visitor.role_name().into(),
        is_past: true,
    };
    greet(pipe, welcome).await?;
    let mut ear = listen(stream, hub, guest, path, true);
    while let Some(answer) = ear.answers.recv().await {
        pipe.send(answer).await?;
    }
    Ok(())
}

/// A file that was kept with a session.
fn kept(reader: &Reader, name: &str) -> Option<String> {
    Some(String::from_utf8_lossy(&reader.file(name).ok()??).into_owned())
}

/// Number before the first record to show, number of the last, and the start.
fn part(reader: &Reader, skip: u64) -> Option<(u64, u64, i64)> {
    let (first, last) = reader.bounds().ok()?;
    let begin = reader.records(first.saturating_sub(1), 1).ok()?.first()?.t;
    let start = begin.checked_add(i64::try_from(skip).ok()?.checked_mul(1_000_000_000)?)?;
    let after = reader.id_before(start).ok()?;
    let end = reader.id_before(start.checked_add(LONGEST_VIEW)?).ok()?.min(last);
    (after < end).then_some((after, end, start))
}
