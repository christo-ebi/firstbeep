//! Changes between the short session that is shown at first, and the whole one that
//! is put together behind it. See `feed`.

use std::cell::RefCell;

use firstbeep_core::ground::Ground;

use super::feed::Which;
use super::source::Server;
use super::{LINK, advance};

/// How long the page may work on the whole session before it draws again, in
/// seconds. This is done ten times a second.
pub(super) const TURN: f64 = 0.02;

thread_local! {
    /// The whole session, while the short one is shown.
    static WHOLE: RefCell<Option<Ground>> = const { RefCell::new(None) };
    /// The session that was shown before the last change.
    static LEFT: RefCell<Option<Ground>> = const { RefCell::new(None) };
}

/// Starts a session with the first of its records, once that is there.
pub(super) fn begin(which: Which) -> Option<Ground> {
    let first = LINK.with_borrow(|link| link.feed.queue(which)?.front().map(|record| record.t))?;
    let ground = Ground::new(Box::new(Server(which)), first - 1.0);
    Some(match which {
        Which::Whole => ground,
        // The numbers of two sessions must not be taken for each other.
        Which::Short => LINK.with_borrow_mut(|link| {
            link.sessions = (link.sessions + 1) % 64;
            ground.number_from(0x8000_0000 + (link.sessions << 24))
        }),
    })
}

/// Shows a new short session if there is one, and the whole one once it has caught up.
pub(super) fn work(shown: &mut Ground, turn: f64) {
    if LINK.with_borrow(|link| link.feed.is_new)
        && let Some(short) = begin(Which::Short)
    {
        LINK.with_borrow_mut(|link| link.feed.is_new = false);
        let before = std::mem::replace(shown, short);
        // It is a short one itself if the connection broke before it was replaced.
        let was_whole = LINK.with_borrow_mut(|link| !std::mem::replace(&mut link.shows_short, true));
        shown.revisions = after(&before);
        if was_whole {
            WHOLE.set(Some(before));
        } else {
            LEFT.set(Some(before));
        }
    }
    if !LINK.with_borrow(|link| link.shows_short) {
        return;
    }
    let Some(mut whole) = WHOLE.take().or_else(|| begin(Which::Whole)) else { return };
    let is_done = advance(&mut whole, Which::Whole, turn) && LINK.with_borrow(|link| link.feed.is_complete());
    // Otherwise the answer would come to a session that did not ask.
    if !is_done || shown.commands.has_orders() {
        WHOLE.set(Some(whole));
        return;
    }
    LINK.with_borrow_mut(|link| {
        link.feed.drop_short();
        link.shows_short = false;
    });
    whole.revisions = after(shown);
    LEFT.set(Some(std::mem::replace(shown, whole)));
}

/// Everything has changed with another session.
fn after(before: &Ground) -> firstbeep_core::ground::Revisions {
    let mut revisions = before.revisions;
    revisions.values += 1;
    revisions.activity += 1;
    revisions.packets += 1;
    revisions
}

/// The session that was shown until just now, if it was changed.
pub fn take_left() -> Option<Ground> {
    LEFT.take()
}
