//! Carries out what a screen asks for.

use std::path::PathBuf;
use std::sync::Arc;

use axum::extract::ws::{Message, WebSocket};
use firstbeep_core::run::Action;
use firstbeep_link::record::{now, seconds};
use firstbeep_link::web::{FromScreen, MOST_IN_A_PART, TOO_LATE, ToScreen, pack};
use firstbeep_link::{Reader, Record};
use futures_util::StreamExt;
use futures_util::stream::SplitStream;
use tokio::sync::{mpsc, watch};

use crate::access::Visitor;
use crate::hub::{self, Hub};
use crate::screen::Guest;
use crate::tests::start as start_test;

/// Listens to one screen.
pub struct Listener {
    pub stream: SplitStream<WebSocket>,
    pub hub: Arc<Hub>,
    pub guest: Guest,
    /// The session it looks at, and whether that is over.
    pub session: PathBuf,
    pub is_past: bool,
    pub answers: mpsc::Sender<hub::Message>,
    /// How many bytes the screen has got.
    pub taken: watch::Sender<u64>,
}

/// What comes of a request: an answer, or nothing to say.
type Outcome = Option<(u64, Result<Vec<u8>, String>)>;

impl Listener {
    /// Goes on until the screen leaves or may not be here any more.
    pub async fn listen(mut self) {
        let mut reader = None;
        while let Some(Ok(message)) = self.stream.next().await {
            let Message::Binary(bytes) = message else { continue };
            let Ok(message) = FromScreen::read(&bytes) else { return };
            let answer = match message {
                FromScreen::Ping { stamp, taken } => {
                    let _ = self.taken.send(taken);
                    Some(ToScreen::Pong { stamp, clock: now() }.to_bytes())
                }
                FromScreen::More { after, until, count } => {
                    let Some(records) = self.older(&mut reader, after, until, count).await else { return };
                    pack([ToScreen::Older(records).to_bytes().as_slice()]).ok()
                }
                // Nothing can be changed in the past.
                _ if self.is_past => None,
                message => {
                    // Asked each time, so that nothing slips through after a session has ended.
                    let Ok(visitor) = self.guest.access.again(&self.guest.visitor) else { return };
                    let outcome = self.carry_out(message, &visitor).await;
                    outcome.map(|(tag, result)| ToScreen::Answer { tag, result }.to_bytes())
                }
            };
            if let Some(answer) = answer
                && self.answers.send(answer.into()).await.is_err()
            {
                return;
            }
        }
    }

    /// Reads a part of the session. None if that is not possible.
    async fn older(&self, reader: &mut Option<Reader>, after: u64, until: u64, count: u64) -> Option<Vec<Record>> {
        let (kept, path) = (reader.take(), self.session.clone());
        // Reading waits for the disk, which must not hold up other screens.
        let read = tokio::task::spawn_blocking(move || {
            let opened = kept.map_or_else(|| Reader::open(&path), Ok)?;
            let mut records = opened.records(after, count.min(MOST_IN_A_PART) as usize)?;
            records.retain(|record| record.id <= until);
            Ok::<_, firstbeep_link::session::Error>((opened, records))
        });
        let (opened, records) = read.await.ok()?.ok()?;
        *reader = Some(opened);
        Some(records)
    }

    async fn carry_out(&self, message: FromScreen, visitor: &Visitor) -> Outcome {
        let hub = &self.hub;
        if let FromScreen::Control { tag, wish } = message {
            let result = if visitor.may_command() { hub.wish(visitor, wish) } else { Err(visitor.refusal()) };
            return result.err().map(|problem| (tag, Err(problem)));
        }
        let can_command = visitor.may_command() && hub.control.is_with(visitor);
        let by = &hub.control.signature(visitor);
        if let Some((tag, at)) = order(&message) {
            if !visitor.may_command() {
                return Some((tag, Err(visitor.refusal())));
            }
            if let Some(late) = lateness(at, now()) {
                return Some((tag, Err(late)));
            }
            if !hub.claim(visitor) {
                return Some((tag, Err(hub.control.refusal())));
            }
        }
        match message {
            FromScreen::Command { tag, line, .. } => return Some((tag, hub.command(&line, by))),
            FromScreen::Raw { tag, bytes, .. } => return Some((tag, hub.raw(bytes, by))),
            FromScreen::Act { tag, action, .. } => {
                let result = match Action::read(&action) {
                    Some(action) => hub.desk.act(action, by.clone()).await,
                    None => Err("The page is of another version. Reload it".into()),
                };
                return result.err().map(|problem| (tag, Err(problem)));
            }
            FromScreen::RunTest { tag, file, test, .. } => {
                return start_test(hub, &file, &test, by).err().map(|problem| (tag, Err(problem)));
            }
            FromScreen::Note { bytes } if visitor.may_write_notes() => hub.note(bytes, by),
            FromScreen::StartLink if can_command => hub.start_link(),
            FromScreen::StopTest if can_command => hub.tests.tell(&ToScreen::StopTest),
            FromScreen::AnswerTest { yes } if can_command => hub.tests.tell(&ToScreen::AnswerTest { yes }),
            _ => {}
        }
        None
    }
}

/// Number and time of a message that commands something. To stop or to pause is
/// never too late, so those have no time.
fn order(message: &FromScreen) -> Option<(u64, i64)> {
    match message {
        FromScreen::Command { tag, at, .. } | FromScreen::Raw { tag, at, .. } | FromScreen::RunTest { tag, at, .. } => {
            Some((*tag, *at))
        }
        FromScreen::Act { tag, at, action } => {
            let is_brake = matches!(Action::read(action), Some(Action::Stop | Action::Pause));
            Some((*tag, if is_brake { 0 } else { *at }))
        }
        _ => None,
    }
}

/// Why a command comes too late, if it does. Whoever gave it looked at another
/// state of the spacecraft.
fn lateness(at: i64, now: i64) -> Option<String> {
    let late = seconds(now.saturating_sub(at));
    (at != 0 && late > TOO_LATE)
        .then(|| format!("It took {late:.0} s to reach the server, which is too long. The network is slow"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn late_commands_are_refused_but_never_a_stop() {
        const SECOND: i64 = 1_000_000_000;
        let command = FromScreen::Command { tag: 4, at: 10 * SECOND, line: "EPS.PING".into() };
        let (tag, at) = order(&command).unwrap();
        assert_eq!((tag, lateness(at, 14 * SECOND)), (4, None));
        assert!(lateness(at, 17 * SECOND).unwrap().contains("7 s"));
        // From a program on this computer, and from a clock that is ahead.
        assert_eq!((lateness(0, SECOND), lateness(at, SECOND)), (None, None));
        for (action, is_brake) in [(Action::Stop, true), (Action::Pause, true), (Action::Skip, false)] {
            let act = FromScreen::Act { tag: 1, at: SECOND, action: action.to_text() };
            assert_eq!(order(&act).unwrap().1 == 0, is_brake, "{action:?}");
        }
    }
}
