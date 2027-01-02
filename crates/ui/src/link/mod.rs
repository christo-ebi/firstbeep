//! The connection to the server.
//!
//! The screens only ever show what the server sends. Nothing in this program can
//! make values up: the public demo is this same program, with a server that runs
//! in the browser and has a simulated spacecraft (`crates/demo`).
//!
//! - this file: what is known about the connection, and the clock
//! - `socket`: the WebSocket, and connecting again
//! - `clock`: what time it is at the server
//! - `control`: who has control, and asking for it
//! - `quality`: how good the connection is, and what is wrong with it
//! - `feed`: records in order, although live ones come before older ones
//! - `catch_up`: the short session at first, the whole one later
//! - `source`: records and orders, as the ground session sees them
//! - `http`: lists, and what is asked for once
//! - `numbers`: under which numbers runs are found in the recording
//! - `sign_in`: whether someone has to sign in, and signing in and out
//! - `start`: from an empty page to a session that is up to date

mod catch_up;
mod clock;
mod control;
mod feed;
mod http;
mod numbers;
mod quality;
mod sign_in;
mod socket;
mod source;
mod start;

use std::cell::RefCell;
use std::rc::Rc;

use firstbeep_core::ground::Ground;
use firstbeep_core::run::Action;
use firstbeep_core::source::Answer;
use firstbeep_link::control::{Control, Person};
use firstbeep_link::interface::Interface;
use firstbeep_link::web::{FromScreen, State, Welcome};

use crate::browser;
use feed::Which;

pub use catch_up::take_left;
pub use control::{call_me, my_name, wish};
pub use http::{fetch_text, request};
pub use quality::{Cause, Trouble};
pub use sign_in::{sign_in, sign_out, take_ended};
pub use source::note_unsent;
pub use start::{Halt, Session, start};

/// Where the data comes from.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Mode {
    /// The present session of the server.
    #[default]
    Live,
    /// A recording.
    Past,
}

/// What the screens show about the connection.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct View {
    pub mode: Mode,
    pub is_connected: bool,
    /// When the connection was lost.
    pub lost_since: Option<f64>,
    pub trouble: Option<Trouble>,
    /// How much of the past has been loaded, in percent, if some is missing.
    pub loaded: Option<u8>,
    /// How long an answer takes, in hundredths of a second.
    pub wait: Option<u32>,
    pub has_recorder: bool,
    pub is_recording: bool,
    /// Nothing is recorded because a person wants it so.
    pub is_stopped: bool,
    pub lost: u64,
    pub strangers: u64,
    /// Has control, and may send commands.
    pub can_command: bool,
    /// Who sits here, and who has control. 0 for someone who never can have it.
    pub me: u64,
    pub can_take: bool,
    pub control: Control,
    /// Who has signed in, and in which role. Empty if nobody has to.
    pub user: String,
    pub role: String,
    /// File name of the session.
    pub session: String,
}

impl View {
    /// Why nothing here is live, if that is so.
    pub fn is_stale(&self) -> bool {
        self.mode == Mode::Live && (!self.is_connected || !self.has_recorder || self.is_too_late())
    }

    /// Why nothing can be commanded from here, for whoever looks at this page.
    pub fn view_only(&self) -> Option<String> {
        let why = match self.mode {
            Mode::Past => Some("This is a recording, so nothing can be sent"),
            Mode::Live if self.can_command => None,
            Mode::Live if self.me != 0 => {
                return self.holder().map(|holder| format!("{} has control", holder.name));
            }
            Mode::Live if self.user.is_empty() => Some("View only: this device cannot send"),
            Mode::Live => Some("View only: your role cannot send"),
        };
        why.map(Into::into)
    }

    /// Who has control. None if whoever commands first gets it.
    pub fn holder(&self) -> Option<&Person> {
        self.control.find(self.control.holder)
    }

    pub fn asks_for_control(&self) -> bool {
        self.control.find(self.me).is_some_and(|person| person.asks)
    }

    /// What is shown is too old to act on.
    pub fn is_too_late(&self) -> bool {
        self.trouble.is_some_and(Trouble::is_serious)
    }
}

/// The session a tab is looking at, if it is a past one, and from which second.
const OPENED: &str = "opened";

/// Shows a recording in this tab.
pub fn open_recording(name: &str, skip: u64) {
    browser::save_for_tab(OPENED, &format!("{skip} {name}"));
    browser::go_to("/");
}

/// Goes back to what is happening now.
pub fn close_recording() {
    browser::save_for_tab(OPENED, "");
    browser::go_to("/");
}

fn opened_recording() -> Option<(String, u64)> {
    let text = browser::load_for_tab(OPENED)?;
    let (skip, name) = text.split_once(' ')?;
    Some((name.to_string(), skip.parse().ok()?))
}

// A page has one thread, and its connection cannot leave it.
thread_local! {
    static LINK: RefCell<Link> = RefCell::new(Link::default());
}

#[derive(Default)]
struct Link {
    /// The recording to open, and from which second, instead of what is live.
    opened: Option<(String, u64)>,
    socket: Option<socket::Socket>,
    /// A connection that is being tried, next to the other if that is still there.
    trial: Option<socket::Socket>,
    /// How many were opened, how many of the last ones failed, and when the next
    /// may be tried.
    sockets: u32,
    tries: usize,
    next_try: f64,
    /// The first answer of the server.
    welcome: Option<Welcome>,
    /// How often the server has said hello.
    connections: u32,
    interfaces: Vec<Interface>,
    control: Control,
    /// This screen asks for control.
    asked: Option<control::Asked>,
    feed: feed::Feed,
    /// The session on the screen is a short one, see `feed`.
    shows_short: bool,
    /// How many short sessions there were.
    sessions: u32,
    answers: Vec<Answer>,
    numbers: numbers::Numbers,
    state: State,
    problem: Option<String>,
    /// What the Bench page shows has changed since this was last asked for.
    new_bench: Option<String>,
    new_alerts: Option<String>,
    /// The same for runsheets.
    has_new_runsheets: bool,
    /// Something to tell the user once.
    message: Option<String>,
    lost_since: Option<f64>,
    /// The time at the server when it last said it.
    spoke: f64,
    /// When something last arrived, by the clock of this device.
    heard: f64,
    /// When the server was last told what has arrived, and whether more has since.
    pinged: f64,
    has_news: bool,
    /// Looked at this time whether the session has ended.
    looked: f64,
    server_clock: clock::ServerClock,
    quality: quality::Quality,
    /// Called when something has arrived.
    on_records: Option<Rc<dyn Fn()>>,
}

impl Link {
    fn is_past(&self) -> bool {
        self.opened.is_some()
    }

    fn has_control(&self) -> bool {
        self.welcome.as_ref().is_some_and(|welcome| self.control.is_with(welcome.me))
    }

    /// Up to here, everything has arrived that there is: records come in order, and
    /// the server says once a second how late it is. What is missing after that is
    /// late, not lost.
    fn sure_until(&self) -> f64 {
        self.feed.last_t.max(firstbeep_link::record::seconds(self.state.clock) - ON_ITS_WAY)
    }

    /// What is wrong with the connection, if anything.
    fn trouble(&mut self) -> Option<Trouble> {
        let now = browser::own_clock();
        if self.lost_since.is_some() {
            let gone = (now - self.heard).max(0.0) as u32;
            return Some(match self.socket {
                _ if !browser::has_network() => Trouble::NoNetwork,
                Some(_) => Trouble::Silent(gone),
                None => Trouble::Broken(gone),
            });
        }
        self.quality.trouble(now)
    }
}

/// The server's time, as it writes it.
fn server_time() -> i64 {
    (browser::now() * 1e9) as i64
}

/// Asks the server to send the packets that start the link once more.
pub fn start_link() {
    socket::send(&FromScreen::StartLink);
}

/// Tells apart what is said about tests from what is said about commands.
const TEST_TAG: u64 = u64::MAX;

/// Asks the server to start, steer or end something.
pub fn act(action: &Action) {
    let message = FromScreen::Act { tag: TEST_TAG, at: server_time(), action: action.to_text() };
    if matches!(action, Action::Stop | Action::Pause) {
        // Always tried, however old the values are.
        tell_unsent(!socket::send_anyway(&message));
    } else {
        order(&message);
    }
}

/// Sends something that commands the spacecraft, or says why not.
fn order(message: &FromScreen) {
    match LINK.with_borrow_mut(Link::refusal) {
        Some(why) => LINK.with_borrow_mut(|link| link.message = Some(format!("Not started. {why}"))),
        None => tell_unsent(!socket::send(message)),
    }
}

fn tell_unsent(is_unsent: bool) {
    if is_unsent {
        LINK.with_borrow_mut(|link| link.message = Some(source::NOT_CONNECTED.into()));
    }
}

/// All alerts, if they have changed since this was last asked.
pub fn take_new_alerts() -> Option<String> {
    LINK.with_borrow_mut(|link| link.new_alerts.take())
}

pub fn run_test(file: &str, test: &str) {
    order(&FromScreen::RunTest { tag: TEST_TAG, at: server_time(), file: file.into(), test: test.into() });
}

pub fn stop_test() {
    tell_unsent(!socket::send_anyway(&FromScreen::StopTest));
}

pub fn answer_test(yes: bool) {
    socket::send(&FromScreen::AnswerTest { yes });
}

/// Something the user should be told, once.
pub fn take_message() -> Option<String> {
    LINK.with_borrow_mut(|link| link.message.take())
}

/// The file that says what the Bench page shows. Empty if there is none.
pub fn bench_file() -> String {
    LINK.with_borrow(|link| link.welcome.as_ref().map(|welcome| welcome.bench.clone()).unwrap_or_default())
}

/// The same, if it has changed since this was last asked.
pub fn take_new_bench() -> Option<String> {
    LINK.with_borrow_mut(|link| link.new_bench.take())
}

/// Whether runsheets may have changed since this was last asked.
pub fn take_new_runsheets() -> bool {
    LINK.with_borrow_mut(|link| std::mem::take(&mut link.has_new_runsheets))
}

/// Where the server has the report on something that began at `started`. None if it is not in the recording.
pub fn report_address(started: f64) -> Option<String> {
    LINK.with_borrow(|link| {
        let number = link.numbers.find(started)?;
        Some(format!("/recordings/{}/report.html?run={number}", link.welcome.as_ref()?.session))
    })
}

/// What is listened on, as the server last said.
pub fn interfaces() -> Vec<Interface> {
    LINK.with_borrow(|link| link.interfaces.clone())
}

/// Calls `on_records` whenever records have arrived.
pub fn listen(on_records: impl Fn() + 'static) {
    LINK.with_borrow_mut(|link| link.on_records = Some(Rc::new(on_records)));
}

pub fn view() -> View {
    LINK.with_borrow_mut(|link| {
        let state = link.state;
        let now = browser::own_clock();
        let gap = link.feed.progress().filter(|(_, since)| link.shows_short && now - since > WORTH_TELLING);
        let wait = link.quality.wait(now);
        View {
            mode: if link.is_past() { Mode::Past } else { Mode::Live },
            is_connected: link.lost_since.is_none(),
            lost_since: link.lost_since,
            trouble: if link.is_past() { None } else { link.trouble() },
            loaded: gap.map(|(part, _)| (part * 100.0) as u8),
            // In steps, so that it does not change all the time.
            wait: wait.map(|wait| ((wait * 20.0).round() * 5.0) as u32),
            has_recorder: state.has_recorder,
            is_recording: state.is_recording,
            is_stopped: state.is_stopped,
            lost: state.lost,
            strangers: state.strangers,
            can_command: link.has_control(),
            me: link.welcome.as_ref().map(|w| w.me).unwrap_or_default(),
            can_take: link.welcome.as_ref().is_some_and(|w| w.can_take),
            control: link.control.clone(),
            user: link.welcome.as_ref().map(|w| w.user.clone()).unwrap_or_default(),
            role: link.welcome.as_ref().map(|w| w.role.clone()).unwrap_or_default(),
            session: link.welcome.as_ref().map(|w| w.session.clone()).unwrap_or_default(),
        }
    })
}

/// How long the page may work on records before it draws again, in seconds.
const TURN: f64 = 0.012;
/// A record that the recorder has just stored may not have reached the server when
/// it says what time it is, in seconds.
const ON_ITS_WAY: f64 = 0.05;
/// Records this close together are worked through in one go.
const TOGETHER: f64 = 0.1;
/// A gap that is closed sooner is not worth a message, in seconds.
const WORTH_TELLING: f64 = 1.5;

/// While a recording is open, it is looked so often whether the user is still
/// signed in, in seconds.
const PAST_LOOK: f64 = 5.0;

/// Works through what has arrived. Returns true once nothing is left.
fn advance(ground: &mut Ground, which: Which, turn: f64) -> bool {
    let started = browser::own_clock();
    // Older records are in order, however long ago they were.
    let until = LINK.with_borrow(|link| {
        let is_older = link.is_past() || (which == Which::Whole && !link.feed.is_complete());
        if is_older { f64::INFINITY } else { link.sure_until() }
    });
    let next = || LINK.with_borrow(|link| link.feed.queue(which)?.front().map(|record| record.t));
    while let Some(t) = next().filter(|t| *t <= until) {
        ground.poll((t + TOGETHER).min(until));
        if browser::own_clock() - started > turn {
            return false;
        }
    }
    true
}

/// Called ten times a second. Works through what has arrived, watches over the
/// connection, and lets time pass while there is one. Returns whether the
/// session is up to date.
pub fn poll(ground: &mut Ground) -> bool {
    if LINK.with_borrow(Link::is_past) {
        // Time stands still, but orders have to be refused.
        ground.poll(browser::now());
        // Nothing else would tell when the session of the user ends.
        sign_in::watch(PAST_LOOK);
        return false;
    }
    catch_up::work(ground, catch_up::TURN);
    let (shown, is_waiting) = LINK.with_borrow(|link| (link.feed.shown(), link.feed.is_new));
    if is_waiting {
        // The next session has not begun, and this one gets nothing any more.
        socket::watch();
        return false;
    }
    let is_done = advance(ground, shown, TURN);
    let until = LINK.with_borrow_mut(|link| {
        let front = link.feed.queue(shown).and_then(|queue| queue.front()).filter(|_| !is_done);
        let behind = front.map_or(0.0, |record| browser::now() - record.t);
        link.quality.is_behind_by(behind);
        link.lost_since.is_none().then(|| link.sure_until())
    });
    socket::watch();
    match until.filter(|_| is_done) {
        Some(until) => {
            ground.poll(until);
            true
        }
        None => false,
    }
}
