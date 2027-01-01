//! From an empty page to a session that shows what is live.

use std::time::Duration;

use firstbeep_core::ground::Ground;
use firstbeep_core::mission::{file, install};
use firstbeep_link::web::Welcome;
use leptos::prelude::{document, set_timeout};
use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_futures::JsFuture;

use super::feed::Which;
use super::quality::Trouble;
use super::sign_in::{Door, look_at_door, take_ended};
use super::source::Server;
use super::{LINK, advance, catch_up, opened_recording, socket};
use crate::browser;

/// A session to show, and its name in what the browser keeps.
pub struct Session {
    pub ground: Ground,
}

/// Why there is nothing to show yet.
pub enum Halt {
    /// Someone has to sign in first.
    SignIn,
    Problem(String),
}

/// If the whole session can be there within this time, in seconds, it is worth
/// waiting for. The screen then does not change soon after it appears.
const WORTH_WAITING: f64 = 2.5;
/// How long the browser may be kept from drawing while loading, in seconds.
const TURN: f64 = 0.03;

/// Opens the session. This can take as long as the server is not there.
pub async fn start() -> Result<Session, Halt> {
    LINK.with_borrow_mut(|link| link.opened = opened_recording());
    let welcome = join().await?;
    let mission = file::load(&welcome.mission).map_err(|problems| {
        let first = problems.first().map(|p| format!("The mission file: {p}"));
        Halt::Problem(first.unwrap_or("The mission file cannot be read".into()))
    })?;
    install(mission);
    if welcome.is_past { Ok(load_past().await) } else { Ok(load_live().await) }
}

/// Waits for the present: what happens now, and all of the last hour if that is quick.
async fn load_live() -> Session {
    let (mut ground, is_short) = loop {
        let (shown, is_empty) = LINK.with_borrow(|link| (link.feed.shown(), has_all(link)));
        if let Some(ground) = catch_up::begin(shown) {
            break (ground, shown == Which::Short);
        }
        if is_empty {
            // Nothing was ever recorded in this session.
            break (Ground::new(Box::new(Server(shown)), browser::now() - 1.0), shown == Which::Short);
        }
        pause("Loading live values", None, 20).await;
    };
    LINK.with_borrow_mut(|link| (link.shows_short, link.feed.is_new) = (is_short, false));
    let mut ready_at = None;
    loop {
        catch_up::work(&mut ground, TURN);
        let shown = LINK.with_borrow(|link| link.feed.shown());
        let is_ready = advance(&mut ground, shown, TURN) && LINK.with_borrow(has_all);
        let progress = LINK.with_borrow(|link| link.feed.progress().map(|(done, _)| done));
        if is_ready {
            let now = browser::own_clock();
            let waited = now - *ready_at.get_or_insert(now);
            if shown == Which::Whole || waited > WORTH_WAITING * progress.unwrap_or(1.0).min(1.0) + 0.3 {
                break;
            }
        }
        pause("Loading the last hour", progress, 0).await;
    }
    // Whoever looks on has not seen another session yet.
    let _ = catch_up::take_left();
    Session { ground }
}

/// What was there when joining has arrived.
fn has_all(link: &super::Link) -> bool {
    link.lost_since.is_none() && link.welcome.as_ref().is_some_and(|welcome| link.feed.last >= welcome.last)
}

async fn load_past() -> Session {
    let mut ground = loop {
        if let Some(ground) = catch_up::begin(Which::Whole) {
            break ground;
        }
        if LINK.with_borrow(|link| link.feed.is_complete()) {
            break Ground::new(Box::new(Server(Which::Whole)), browser::now() - 1.0);
        }
        pause("Loading the recording", Some(0.0), 10).await;
    };
    loop {
        let is_done = advance(&mut ground, Which::Whole, TURN);
        let progress = LINK.with_borrow(|link| link.feed.progress().map(|(done, _)| done));
        if is_done && progress.is_none() {
            break;
        }
        pause("Loading the recording", progress.or(Some(1.0)), 0).await;
    }
    let end = ground.history.last_t() + 1.0;
    browser::set_clock(browser::Clock::Stopped(end));
    ground.poll(end);
    Session { ground }
}

/// Connects, again and again, until the server answers.
async fn join() -> Result<Welcome, Halt> {
    loop {
        match look_at_door().await {
            Door::SignInFirst => return Err(Halt::SignIn),
            Door::Shut(why) => {
                say(&why, None);
                rest(1_000).await;
                continue;
            }
            // If it does not answer, connecting will not work either, and says so.
            Door::Open => _ = take_ended(),
            Door::Unknown => {}
        }
        loop {
            let (welcome, problem, tries) =
                LINK.with_borrow_mut(|link| (link.welcome.clone(), link.problem.take(), link.tries));
            if let Some(welcome) = welcome {
                return Ok(welcome);
            }
            if let Some(problem) = problem {
                if LINK.with_borrow(|link| link.opened.is_some()) {
                    super::browser::save_for_tab(super::OPENED, "");
                    return Err(Halt::Problem(problem));
                }
                say(&problem, None);
                rest(1_000).await;
                // Someone may have to sign in by now.
                break;
            }
            match tries {
                0 => pause("Connecting to the server", None, 25).await,
                _ => {
                    socket::watch();
                    say(&format!("The server does not answer. Trying again, {} times so far", tries), None);
                    rest(100).await;
                }
            }
        }
    }
}

/// Lets the browser draw and take in what arrives, and says what is going on. If
/// the connection is bad, it says that instead.
async fn pause(text: &str, progress: Option<f64>, milliseconds: u64) {
    socket::watch();
    let trouble = LINK.with_borrow_mut(|link| link.trouble());
    let seconds = |s: u32| if s < 4 { String::new() } else { format!(" for {s} s") };
    match trouble {
        Some(Trouble::NoNetwork) => say("This device has no network. Waiting for it", progress),
        Some(Trouble::Broken(s)) => say(&format!("The connection broke. Connecting again{}", seconds(s)), progress),
        Some(Trouble::Silent(s)) => say(&format!("The network is very slow: nothing came{}", seconds(s)), progress),
        Some(_) => say(&format!("{text}. The network is slow"), progress),
        None => say(text, progress),
    }
    rest(milliseconds).await;
}

/// Writes under the loading picture, and moves the bar. Without a number, the bar
/// only shows that something goes on.
fn say(text: &str, progress: Option<f64>) {
    let text = match progress {
        Some(part) if part > 0.0 => format!("{text}, {:.0} %", (part * 100.0).min(100.0)),
        _ => text.to_string(),
    };
    let find = |id| document().get_element_by_id(id);
    if let Some(note) = find("boot-note").filter(|note| note.text_content().as_ref() != Some(&text)) {
        note.set_text_content(Some(&text));
    }
    let Some(bar) = find("boot-bar").and_then(|bar| bar.dyn_into::<web_sys::HtmlElement>().ok()) else { return };
    let _ = bar.class_list().toggle_with_force("waiting", progress.is_none());
    let part = progress.unwrap_or(1.0).clamp(0.0, 1.0);
    let _ = bar.style().set_property("transform", &format!("scaleX({part:.3})"));
}

/// Waits for so many milliseconds.
async fn rest(milliseconds: u64) {
    let promise = js_sys::Promise::new(&mut |done, _| {
        let finish = move || {
            let _ = done.call0(&JsValue::NULL);
        };
        set_timeout(finish, Duration::from_millis(milliseconds));
    });
    let _ = JsFuture::from(promise).await;
}
