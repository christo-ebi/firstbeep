//! What the screens share. Components get it with [`use_ctx`].
//!
//! Everything that comes from the spacecraft is behind [`Ctx::read`] and
//! [`Ctx::memo`]. They take the [`Topic`] that is of interest, so that a
//! component is updated only when that has changed.

mod bench;
mod desk;
pub mod extras;
mod runs;
pub mod series;
pub mod settings;
mod shared;
mod sheet_files;
mod sheets;
pub mod storage;
mod traffic;

use std::time::Duration;

use firstbeep_core::ground::{Ground, Revisions};
use firstbeep_core::language::{CommandRequest, Entry};
use firstbeep_core::mission::{Layout, Param, Subsystem};
use firstbeep_core::run::{Action, Alert};
use leptos::prelude::*;

use crate::browser;
use crate::link::{self, Mode, Session, View};
pub use bench::save as save_bench;
pub use desk::Desk;
pub use runs::Runs;
pub use series::ChartLine;
pub use settings::{Marks, Settings, Theme};
pub use sheet_files::Saved;
pub use sheets::Sheets;
pub use traffic::{Snapshot, Traffic};

/// How often packets are taken from the link.
const POLL: Duration = Duration::from_millis(100);

/// What a component wants to be told about.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Topic {
    /// Values, health and packet counts.
    Values,
    /// Commands, the schedule, events and notes.
    Activity,
    Packets,
    Everything,
}

#[derive(Clone, Copy)]
pub struct Ctx {
    ground: StoredValue<Ground>,
    // One signal per topic. The numbers have no meaning, they only change.
    values: RwSignal<u64>,
    activity: RwSignal<u64>,
    packets: RwSignal<u64>,
    /// Whole seconds, for clocks and "x s ago".
    pub now: RwSignal<f64>,
    /// The connection to the server.
    pub link: RwSignal<View>,
    pub settings: Settings,
    pub desk: Desk,
    pub runs: Runs,
    pub sheets: Sheets,
    pub traffic: Traffic,
    /// What the Bench page shows.
    pub bench: RwSignal<Layout>,
    /// Lines on the Compare page.
    pub compare: RwSignal<Vec<ChartLine>>,
    /// Changes when the screens show another session: at first a short one, then
    /// the whole one. Numbers of packets and commands mean something else then.
    pub session: RwSignal<u32>,
    /// When the last alert was raised that this screen has shown.
    alert_shown: StoredValue<f64>,
    pub shows_palette: RwSignal<bool>,
    pub shows_settings: RwSignal<bool>,
    /// The sidebar covers the page, on narrow screens.
    pub shows_drawer: RwSignal<bool>,
}

/// Whether this screen may write what belongs to the mission.
pub fn may_change(link: &View) -> bool {
    link.mode == Mode::Live && link.can_command
}

/// Old values look different on every page.
fn show_age(link: &View) {
    browser::set_root_attribute("data-stale", if link.is_stale() { "true" } else { "false" });
}

pub fn use_ctx() -> Ctx {
    expect_context::<Ctx>()
}

impl Ctx {
    /// Starts the session. Called once, by the app itself.
    pub fn provide(session: Session) -> Ctx {
        let now = browser::now();
        let compare = storage::load("compare").map(|text| series::from_text(&text)).unwrap_or_default();
        let ctx = Ctx {
            ground: StoredValue::new(session.ground),
            values: RwSignal::new(0),
            activity: RwSignal::new(0),
            packets: RwSignal::new(0),
            now: RwSignal::new(now.floor()),
            link: RwSignal::new(link::view()),
            settings: Settings::load(),
            desk: Desk::load(),
            runs: Runs::new(),
            sheets: Sheets::load(),
            traffic: Traffic::new(),
            bench: RwSignal::new(bench::load()),
            compare: RwSignal::new(compare),
            session: RwSignal::new(0),
            alert_shown: StoredValue::new(0.0),
            shows_palette: RwSignal::new(false),
            shows_settings: RwSignal::new(false),
            shows_drawer: RwSignal::new(false),
        };
        provide_context(ctx);
        ctx.link.with_untracked(show_age);
        // Later only told about changes, but it can be known by now.
        ctx.sheets.can_change.set(ctx.link.with_untracked(may_change));
        ctx.sheets.keep(ctx);
        Effect::new(move |_| storage::save("compare", &series::to_text(&ctx.compare.get())));
        if let Ok(timer) = set_interval_with_handle(move || ctx.poll(), POLL) {
            on_cleanup(move || timer.clear());
        }
        // Between two polls, what arrives is shown with the next frame.
        let is_due = StoredValue::new(false);
        link::listen(move || {
            if !is_due.try_get_value().unwrap_or(true) {
                is_due.set_value(true);
                request_animation_frame(move || {
                    is_due.set_value(false);
                    ctx.poll();
                });
            }
        });
        ctx
    }

    /// Reads from the ground session, and again whenever `topic` changes.
    pub fn read<T>(self, topic: Topic, read: impl FnOnce(&Ground) -> T) -> T {
        match topic {
            Topic::Values => self.values.track(),
            Topic::Activity => self.activity.track(),
            Topic::Packets => self.packets.track(),
            Topic::Everything => {
                self.values.track();
                self.activity.track();
                self.packets.track();
            }
        }
        self.ground.with_value(read)
    }

    /// Reads once, without being told about changes.
    pub fn peek<T>(self, read: impl FnOnce(&Ground) -> T) -> T {
        self.ground.with_value(read)
    }

    /// A value worked out from the session. Whoever uses it is told only when
    /// the result is different.
    pub fn memo<T: PartialEq + Send + Sync + 'static>(
        self,
        topic: Topic,
        read: impl Fn(&Ground) -> T + Send + Sync + 'static,
    ) -> Memo<T> {
        Memo::new(move |_| self.read(topic, &read))
    }

    /// Changes the session, then tells the topics that are different.
    fn update(self, change: impl FnOnce(&mut Ground, f64)) {
        let mut before = Revisions::default();
        let mut after = before;
        self.ground.update_value(|ground| {
            before = ground.revisions;
            change(ground, browser::now());
            after = ground.revisions;
        });
        let tell = |signal: RwSignal<u64>, before: u64, after: u64| {
            if before != after {
                *signal.write_untracked() = after;
                shared::renew_listeners(signal);
            }
        };
        tell(self.values, before.values, after.values);
        tell(self.activity, before.activity, after.activity);
        tell(self.packets, before.packets, after.packets);
    }

    /// Takes in what has arrived and goes on with what is running.
    fn poll(self) {
        self.update(|ground, now| {
            link::poll(ground);
            self.runs.show(ground);
            self.show_raised(ground, now);
        });
        if let Some(before) = link::take_left() {
            self.follow_session(&before);
        }
        if let Some(message) = link::take_message() {
            self.desk.show_message(message);
        }
        if let Some(text) = link::take_new_alerts() {
            self.desk.alerts.set(Alert::list_from_text(&text));
        }
        if let Some(text) = link::take_new_bench() {
            self.bench.set(Layout::read(&text));
        }
        if link::take_new_runsheets() {
            self.sheets.files.sync(self);
        }
        let view = link::view();
        if self.link.with_untracked(|link| *link != view) {
            show_age(&view);
            self.sheets.can_change.set(may_change(&view));
            *self.link.write_untracked() = view;
            shared::renew_listeners(self.link);
        }
        let now = browser::now().floor();
        if now != self.now.get_untracked() {
            *self.now.write_untracked() = now;
            shared::renew_listeners(self.now);
            self.settings.check_device_theme();
            self.sheets.files.try_again(self, now);
        }
    }

    /// Forgets what listened to the shared signals on the page before. Called
    /// after each change of page.
    pub fn renew_listeners(self) {
        use shared::renew_listeners as renew;
        self.settings.renew_listeners();
        self.desk.renew_listeners();
        self.runs.renew_listeners();
        self.sheets.renew_listeners();
        self.traffic.renew_listeners();
        renew(self.bench);
        renew(self.compare);
        renew(self.link);
        renew(self.session);
        renew(self.shows_palette);
        renew(self.shows_settings);
        renew(self.shows_drawer);
    }

    /// Shows an alert that was just raised, whoever noticed it.
    fn show_raised(self, ground: &Ground, now: f64) {
        /// Older ones are no news, such as when a recording is opened.
        const RECENT: f64 = 10.0;
        // By its time, because another session can count them differently.
        let shown = self.alert_shown.get_value();
        let Some((t, raised)) = ground.raised.1.as_ref().filter(|(t, _)| *t > shown) else { return };
        self.alert_shown.set_value(*t);
        if now - t < RECENT {
            self.desk.show_toast(Some(raised.condition.param), raised.text());
        }
    }

    /// Goes on in another session with what was looked at in the one before.
    fn follow_session(self, before: &Ground) {
        let sent = self.desk.last_sent.get_untracked().and_then(|id| before.commands.get(id));
        if let Some(sent) = sent {
            let same = |ground: &Ground| {
                ground.commands.iter().rev().find(|c| (c.t, c.count) == (sent.t, sent.count)).map(|c| c.id)
            };
            self.desk.last_sent.set(self.peek(same));
        }
        self.runs.forget_shown();
        *self.session.write_untracked() += 1;
        shared::renew_listeners(self.session);
    }

    /// Why nothing can be commanded here, if that is so. Tracks changes.
    pub fn view_only(self) -> Option<String> {
        self.link.with(View::view_only)
    }

    /// Sends a command at once and shows its progress.
    pub fn send(self, request: CommandRequest) {
        self.update(|ground, now| {
            let id = ground.send(request, now);
            self.desk.last_sent.set(Some(id));
        });
    }

    /// Does what an entry in the command box says, and remembers it.
    pub fn run_entry(self, entry: Entry, text: String, subsystem: Option<Subsystem>) {
        self.desk.remember(text.clone());
        match entry {
            Entry::Command(request) => self.send(request),
            Entry::Queue(_) => {
                self.desk.last_sent.set(None);
                self.runs.start_queue(text, subsystem);
            }
            Entry::Note(note) => match link::note_unsent() {
                Some(why) => self.desk.show_message(why.into()),
                None => self.update(|ground, now| ground.note(note, subsystem, now)),
            },
            Entry::Alert(condition) => self.runs.act(Action::AddAlert(condition.source())),
            Entry::Raw(raw) => self.update(|ground, now| {
                let id = ground.send_raw(raw, now);
                self.desk.last_sent.set(id);
            }),
        }
    }

    /// Last value received for a parameter, however old. Not a number if there
    /// was none.
    pub fn last_value(self, param: Param) -> Signal<f64> {
        self.number(move |g| g.history.last_received(param).map_or(f64::NAN, |(_, value)| value))
    }

    /// Present value. Not a number if nothing arrives.
    pub fn live_value(self, param: Param) -> Signal<f64> {
        self.number(move |g| g.history.latest(param))
    }

    /// Compares by bits, because "not a number" is never equal to itself.
    fn number(self, read: impl Fn(&Ground) -> f64 + Send + Sync + 'static) -> Signal<f64> {
        let bits = self.memo(Topic::Values, move |g| read(g).to_bits());
        Signal::derive(move || f64::from_bits(bits.get()))
    }
}
