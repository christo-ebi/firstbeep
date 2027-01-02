//! The WebSocket to the server, and connecting again.
//!
//! A connection that has gone silent may only be slow, or it may be dead, as after
//! a change from Wi-Fi to the mobile network. Nobody can tell. So it is kept, and
//! another one is tried next to it. Whichever brings something first is used.

use firstbeep_core::source::Answer;
use firstbeep_link::record::seconds;
use firstbeep_link::web::{FromScreen, ToScreen, VERSION, Welcome, unpack};
use js_sys::{ArrayBuffer, Uint8Array};
use leptos::prelude::window;
use wasm_bindgen::JsCast;
use wasm_bindgen::closure::Closure;
use web_sys::{BinaryType, Event, MessageEvent, WebSocket};

use super::control::Asked;
use super::{LINK, Link, TEST_TAG, sign_in};
use crate::browser;
use crate::folder::in_folder;

/// The server speaks once a second. After a longer silence nothing is live any
/// more, even if nobody said so.
const SILENCE: f64 = 3.5;
/// After this much, another connection is tried.
const TRY_ANOTHER: f64 = 5.0;
/// Seconds a new connection has until the server greets.
const TIME_TO_GREET: f64 = 15.0;
/// Pauses between tries that failed, in seconds. The last one goes on.
const PAUSES: [f64; 4] = [1.0, 2.0, 4.0, 8.0];
/// The server is told what has arrived at least and at most so often, in seconds.
const PING: (f64, f64) = (1.0, 0.4);
/// The past is only asked for while what is live is not later than this.
const CALM: f64 = 1.0;

pub(super) struct Socket {
    number: u32,
    socket: WebSocket,
    opened: f64,
    /// Bytes that have arrived.
    taken: u64,
    is_closed: bool,
    _on_message: Closure<dyn Fn(MessageEvent)>,
    _on_open: Closure<dyn Fn(Event)>,
    _on_end: Closure<dyn Fn(Event)>,
}

impl Drop for Socket {
    fn drop(&mut self) {
        // The callbacks go with this, so nothing may call them any more.
        self.socket.set_onmessage(None);
        self.socket.set_onopen(None);
        self.socket.set_onclose(None);
        let _ = self.socket.close();
    }
}

impl Socket {
    fn open(number: u32, first: Vec<u8>) -> Option<Socket> {
        let location = window().location();
        let kind = if location.protocol().is_ok_and(|p| p == "https:") { "wss" } else { "ws" };
        let address = format!("{kind}://{}{}", location.host().unwrap_or_default(), in_folder("/link"));
        let socket = WebSocket::new(&address).ok()?;
        socket.set_binary_type(BinaryType::Arraybuffer);
        let hello = socket.clone();
        let on_open = Closure::<dyn Fn(Event)>::new(move |_| {
            let _ = hello.send_with_u8_array(&first);
        });
        let on_message = Closure::<dyn Fn(MessageEvent)>::new(move |event: MessageEvent| {
            if let Ok(buffer) = event.data().dyn_into::<ArrayBuffer>() {
                take(number, &Uint8Array::new(&buffer).to_vec());
            }
        });
        // Only marked, because it cannot go while it calls this.
        let on_end = Closure::<dyn Fn(Event)>::new(move |_| {
            LINK.with_borrow_mut(|link| {
                let sockets = [&mut link.socket, &mut link.trial].into_iter().flatten();
                sockets.filter(|socket| socket.number == number).for_each(|socket| socket.is_closed = true);
            });
        });
        socket.set_onopen(Some(on_open.as_ref().unchecked_ref()));
        socket.set_onmessage(Some(on_message.as_ref().unchecked_ref()));
        socket.set_onclose(Some(on_end.as_ref().unchecked_ref()));
        Some(Socket {
            number,
            socket,
            opened: browser::own_clock(),
            taken: 0,
            is_closed: false,
            _on_message: on_message,
            _on_open: on_open,
            _on_end: on_end,
        })
    }

    pub fn send(&self, message: &FromScreen) -> bool {
        self.socket.ready_state() == WebSocket::OPEN && self.socket.send_with_u8_array(&message.to_bytes()).is_ok()
    }
}

/// Sends a message over a connection that is alive.
pub(super) fn send(message: &FromScreen) -> bool {
    LINK.with_borrow(|link| link.lost_since.is_none() && link.socket.as_ref().is_some_and(|s| s.send(message)))
}

/// The same for what must be tried even if the connection seems dead.
pub(super) fn send_anyway(message: &FromScreen) -> bool {
    LINK.with_borrow(|link| link.socket.as_ref().is_some_and(|socket| socket.send(message)))
}

/// Watches over the connection: notices silence, connects again, and asks for
/// older records. Called ten times a second.
pub(super) fn watch() {
    let is_connecting = LINK.with_borrow_mut(|link| {
        let now = browser::own_clock();
        link.look_after_socket(now);
        let is_connecting = link.is_due_to_connect(now);
        if is_connecting {
            link.connect(now);
        }
        is_connecting
    });
    if is_connecting {
        // Maybe the server ended it, because nobody is signed in any more.
        sign_in::watch(PAUSES[0]);
    }
}

/// Takes in a message from the server.
fn take(number: u32, bytes: &[u8]) {
    let messages = unpack(bytes);
    let callback = LINK.with_borrow_mut(|link| {
        let now = browser::own_clock();
        let Ok(messages) = messages else {
            link.problem = Some("The server sent something unreadable".into());
            return None;
        };
        for message in messages {
            link.take_from(number, message, now);
        }
        if let Some(socket) = link.socket.as_mut().filter(|socket| socket.number == number) {
            socket.taken += bytes.len() as u64;
            let silent = now - link.heard;
            (link.heard, link.has_news) = (now, true);
            if link.lost_since.take().is_some() {
                link.recover(silent, now);
            }
            link.ping(now);
            return link.on_records.clone();
        }
        None
    });
    // Outside of the borrow, because it reads what has arrived.
    if let Some(callback) = callback {
        callback();
    }
}

impl Link {
    /// A recording that has arrived in full.
    fn is_all_here(&self) -> bool {
        self.is_past() && self.welcome.is_some() && self.feed.is_complete()
    }

    fn is_silent(&self, now: f64) -> bool {
        // A recording only speaks when asked.
        let is_expecting = !self.is_past() || self.feed.is_waiting();
        is_expecting && now - self.heard > SILENCE
    }

    fn look_after_socket(&mut self, now: f64) {
        if self.is_all_here() {
            // Everything is here, so no connection is needed.
            (self.socket, self.trial, self.lost_since) = (None, None, None);
            return;
        }
        let is_closed = self.socket.as_ref().is_some_and(|socket| socket.is_closed);
        if is_closed || (self.socket.is_some() && self.is_silent(now)) {
            self.lose(now);
        }
        if is_closed {
            self.socket = None;
        }
        if self.trial.as_ref().is_some_and(|trial| trial.is_closed || now - trial.opened > TIME_TO_GREET) {
            self.trial = None;
            self.next_try = now + PAUSES.get(self.tries).or(PAUSES.last()).copied().unwrap_or(1.0);
            self.tries += 1;
        }
        if self.lost_since.is_none() {
            if self.welcome.is_some() && !self.is_past() {
                self.quality.has_age(browser::now() - self.spoke);
            }
            self.ping(now);
            let is_calm = self.quality.late() < CALM;
            if let Some(socket) = self.socket.as_ref().filter(|_| is_calm)
                && let Some(question) = self.feed.ask(now)
                && !socket.send(&question)
            {
                self.feed.forget_question();
            }
        }
    }

    /// Tells the server what has arrived, and asks for its clock.
    fn ping(&mut self, now: f64) {
        let pause = now - self.pinged;
        if self.is_past() || !(pause > PING.0 || (self.has_news && pause > PING.1)) {
            return;
        }
        if let Some(socket) = &self.socket
            && socket.send(&FromScreen::Ping { stamp: now.to_bits(), taken: socket.taken })
        {
            (self.pinged, self.has_news) = (now, false);
            self.quality.asked(now);
        }
    }

    fn is_due_to_connect(&self, now: f64) -> bool {
        let is_needed = self.socket.is_none() || (self.is_silent(now) && now - self.heard > TRY_ANOTHER);
        is_needed && !self.is_all_here() && self.trial.is_none() && now >= self.next_try
    }

    fn connect(&mut self, now: f64) {
        let first = match (&self.opened, &self.welcome) {
            (Some((session, skip)), _) => FromScreen::Open { version: VERSION, session: session.clone(), skip: *skip },
            (None, welcome) => {
                let session = welcome.as_ref().map(|welcome| welcome.session.clone()).unwrap_or_default();
                FromScreen::Join { version: VERSION, session, after: self.feed.last }
            }
        };
        self.sockets += 1;
        self.trial = Socket::open(self.sockets, first.to_bytes());
        if self.trial.is_none() {
            self.next_try = now + PAUSES[0];
        }
    }

    fn lose(&mut self, now: f64) {
        if self.lost_since.is_none() {
            self.lost_since = Some(browser::now());
            // Time stands still, so that nothing looks newer than it is.
            browser::set_clock(browser::Clock::Stopped(browser::now()));
            self.quality.broke(now);
        }
    }

    /// Something comes again, after so many seconds.
    fn recover(&mut self, silent: f64, now: f64) {
        self.set_clock();
        self.quality.connected();
        // Shorter ones are only noticed by who looks at the time.
        if silent > TRY_ANOTHER && !self.is_past() {
            self.message = Some(format!("Connected again after {silent:.0} s without live data"));
        }
        if self.trial.is_some() {
            // The old connection was only slow.
            self.trial = None;
            self.next_try = now;
        }
    }

    fn set_clock(&self) {
        browser::set_clock(browser::Clock::Ahead(self.server_clock.ahead()));
    }

    fn take_from(&mut self, number: u32, message: ToScreen, now: f64) {
        if self.trial.as_ref().is_some_and(|trial| trial.number == number) {
            return match message {
                ToScreen::Welcome(welcome) => self.greet(welcome, now),
                ToScreen::Problem(problem) => self.problem = Some(problem),
                _ => {}
            };
        }
        if self.socket.as_ref().is_none_or(|socket| socket.number != number) {
            return;
        }
        match message {
            ToScreen::Records(records) => {
                for record in records {
                    self.numbers.take(&record);
                    self.feed.take(record);
                }
            }
            ToScreen::Older(records) => {
                records.iter().for_each(|record| self.numbers.take(record));
                let bytes: usize = records.iter().map(|record| record.bytes.len()).sum();
                if let Some(took) = self.feed.take_older(records, now) {
                    self.quality.speed = Some(bytes as f64 / took.max(0.001));
                }
            }
            ToScreen::Skipped(after) => self.go_on(after, now),
            ToScreen::Answer { tag: TEST_TAG, result } => self.message = result.err(),
            ToScreen::Answer { tag, result } => self.answers.push(Answer { id: tag as u32, result }),
            ToScreen::State(state) => {
                (self.state, self.spoke) = (state, seconds(state.clock));
                self.server_clock.take(seconds(state.clock), None, now);
                self.set_clock();
                self.quality.heard(browser::now() - seconds(state.clock));
            }
            ToScreen::Pong { stamp, clock } => {
                let asked = f64::from_bits(stamp);
                self.server_clock.take(seconds(clock), Some(asked), now);
                self.quality.answered(now - asked);
            }
            ToScreen::Bench(text) => {
                self.welcome.iter_mut().for_each(|welcome| welcome.bench.clone_from(&text));
                self.new_bench = Some(text);
            }
            ToScreen::Alerts(text) => self.new_alerts = Some(text),
            ToScreen::Interfaces(interfaces) => self.interfaces = interfaces,
            ToScreen::Control(control) => self.control_is(control),
            ToScreen::RunsheetsChanged => self.has_new_runsheets = true,
            ToScreen::Problem(problem) => self.problem = Some(problem),
            // Only for the program that runs a test, or already here.
            ToScreen::StopTest | ToScreen::AnswerTest { .. } | ToScreen::Welcome(_) => {}
        }
    }

    /// The server answers on the new connection, which takes the place of the old.
    fn greet(&mut self, welcome: Welcome, now: f64) {
        self.connections += 1;
        if let Some(before) = &self.welcome {
            // Numbers and names mean something else now, so start from nothing.
            if (&before.session, &before.mission) != (&welcome.session, &welcome.mission) {
                return browser::reload();
            }
        }
        let asked = self.trial.as_ref().map(|trial| trial.opened);
        self.socket = self.trial.take();
        (self.tries, self.next_try, self.problem) = (0, now + PAUSES[0], None);
        self.server_clock.take(seconds(welcome.clock), asked, now);
        self.feed.forget_question();
        if self.welcome.is_none() {
            self.feed.begin(welcome.shown_after, welcome.pushed_after, welcome.is_past, now);
            self.set_clock();
        } else if !welcome.is_past {
            self.go_on(welcome.pushed_after, now);
        }
        // Either may have changed while there was no connection.
        self.new_bench = Some(welcome.bench.clone());
        self.has_new_runsheets = true;
        // Not in `state`: the records up to this moment are still to come.
        self.spoke = seconds(welcome.clock);
        let (control, is_first) = (welcome.control.clone(), self.welcome.is_none());
        self.welcome = Some(welcome);
        if is_first {
            // No news for someone who has just come.
            self.control = control;
        } else {
            // The server has forgotten the question, which is no answer to it.
            self.asked = self.asked.map(|_| Asked::Sent);
            self.control_is(control);
        }
        self.introduce();
    }

    fn go_on(&mut self, pushed_after: u64, now: f64) {
        if !self.feed.go_on(pushed_after, now) {
            // Starting from nothing is quicker than to load all that.
            browser::reload();
        }
    }
}
