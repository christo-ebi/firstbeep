//! Whether someone has to sign in, and signing in and out.

use wasm_bindgen_futures::spawn_local;

use super::{LINK, fetch_text, request};
use crate::browser;

/// Kept while the page loads itself again, so that it can say why.
const ENDED: &str = "session-ended";

/// What the server says at its door.
pub(super) enum Door {
    Open,
    SignInFirst,
    /// Nobody can get in, for this reason.
    Shut(String),
    /// It did not answer.
    Unknown,
}

pub(super) async fn look_at_door() -> Door {
    let Some(text) = fetch_text("/sign-in").await else { return Door::Unknown };
    match text.split_once('\n').unwrap_or((&text, "")) {
        ("needed", _) => Door::SignInFirst,
        ("broken", why) => Door::Shut(why.into()),
        _ => Door::Open,
    }
}

/// Looks whether the session has ended, unless that was done in the last seconds.
/// If it has, the page starts anew and asks to sign in.
pub(super) fn watch(pause: f64) {
    let is_due = LINK.with_borrow_mut(|link| {
        let now = browser::own_clock();
        let is_due = now - link.looked >= pause;
        if is_due {
            link.looked = now;
        }
        is_due
    });
    if !is_due {
        return;
    }
    spawn_local(async {
        if matches!(look_at_door().await, Door::SignInFirst | Door::Shut(_)) {
            browser::save_for_tab(ENDED, "1");
            browser::reload();
        }
    });
}

/// Whether this page was open when the session ended. Only true once.
pub fn take_ended() -> bool {
    let has_ended = browser::load_for_tab(ENDED).is_some_and(|text| !text.is_empty());
    browser::save_for_tab(ENDED, "");
    has_ended
}

/// An error says in words for the user why it was not possible.
pub async fn sign_in(name: &str, password: &str) -> Result<(), String> {
    request("POST", "/sign-in", Some(format!("{name}\n{password}").into())).await
}

/// Ends the session on this device, in all its tabs.
pub fn sign_out() {
    spawn_local(async {
        match request("POST", "/sign-out", None).await {
            Ok(()) => browser::reload(),
            Err(why) => LINK.with_borrow_mut(|link| link.message = Some(format!("Still signed in. {why}"))),
        }
    });
}
