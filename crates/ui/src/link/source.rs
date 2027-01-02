//! Records and orders, as the ground session sees them.

use firstbeep_core::source::{Answer, DataSource, Order, Received};
use firstbeep_link::web::FromScreen;

use super::feed::Which;
use super::{LINK, Link, server_time, socket};

/// The server, in place of a link of our own.
pub(super) struct Server(pub Which);

impl DataSource for Server {
    fn send(&mut self, _packet: &[u8], _now: f64) {
        // Never called: everything is ordered from the server.
    }

    fn receive(&mut self, now: f64) -> Vec<Received> {
        LINK.with_borrow_mut(|link| link.feed.hand_over(self.0, now))
    }

    fn order(&mut self, id: u32, order: Order) -> bool {
        let (tag, at) = (id.into(), server_time());
        let is_note = matches!(order, Order::Note(_));
        let message = match order {
            Order::Command(line) => FromScreen::Command { tag, at, line },
            Order::Raw(bytes) => FromScreen::Raw { tag, at, bytes },
            Order::Note(bytes) => FromScreen::Note { bytes },
        };
        let problem = LINK.with_borrow_mut(Link::refusal).filter(|_| !is_note);
        let problem = problem.or_else(|| (!socket::send(&message)).then(|| NOT_CONNECTED.into()));
        if let Some(reason) = problem.filter(|_| !is_note) {
            LINK.with_borrow_mut(|link| link.answers.push(Answer { id, result: Err(reason) }));
        }
        true
    }

    fn connections(&self) -> u32 {
        LINK.with_borrow(|link| link.connections)
    }

    fn answers(&mut self) -> Vec<Answer> {
        LINK.with_borrow_mut(|link| {
            // Orders are given by whoever looks at the session on the screen.
            if link.feed.shown() == self.0 { std::mem::take(&mut link.answers) } else { vec![] }
        })
    }
}

pub(super) const NOT_CONNECTED: &str = "There is no connection to the server";

impl Link {
    /// Why nothing can be commanded from this screen right now, if that is so.
    pub(super) fn refusal(&mut self) -> Option<String> {
        if self.is_past() {
            return Some("This is a recording".into());
        }
        if self.lost_since.is_some() {
            return Some(NOT_CONNECTED.into());
        }
        self.trouble()
            .filter(|trouble| trouble.is_serious())
            .map(|_| format!("The values on this screen are {:.0} s old", self.quality.late()))
    }
}

/// Why a note cannot be kept right now, if that is so.
pub fn note_unsent() -> Option<&'static str> {
    LINK.with_borrow(|link| match (link.is_past(), link.lost_since) {
        (true, _) => Some("Notes cannot be added to a recording"),
        // The server takes none either.
        _ if link.welcome.as_ref().is_some_and(|w| !w.user.is_empty() && w.me == 0) => {
            Some("Your role can only look, so the note was not kept")
        }
        (_, Some(_)) => Some("The note was not kept: there is no connection to the server"),
        _ => None,
    })
}
