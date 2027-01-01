//! What the packet list shows, and when it changes.
//!
//! - The details never change by themselves. The newest packet is chosen once.
//! - New packets come into the list together, once a second.
//! - The list waits while someone reads: while it is pointed at, scrolled down,
//!   paused, or after a packet was chosen. A button tells how many are waiting.

use std::time::Duration;

use firstbeep_core::ground::{Gap, Ground, Packet};
use firstbeep_core::mission::{App, Scope, Subsystem};
use firstbeep_core::proto::MessageKind;
use leptos::prelude::*;
use web_sys::{HtmlElement, ScrollBehavior, ScrollToOptions, wasm_bindgen::JsCast};

use crate::browser;
use crate::components::scope_of;
use crate::link::Mode;
use crate::state::{Ctx, Topic};

const SHOWN: usize = 40;
/// More waiting packets than this are not counted one by one.
pub const MOST_WAITING: usize = 99;

#[derive(Clone, Copy, PartialEq)]
pub enum Filter {
    All,
    Commands,
    Telemetry,
    Verification,
    Damaged,
    /// Of an app that the mission file names.
    Known,
    Unknown,
}

impl Filter {
    pub const ALL: [(Filter, &str); 7] = [
        (Filter::All, "All"),
        (Filter::Commands, "Commands"),
        (Filter::Telemetry, "Telemetry"),
        (Filter::Verification, "Verification"),
        (Filter::Damaged, "Damaged"),
        (Filter::Known, "In mission file"),
        (Filter::Unknown, "Not in mission file"),
    ];

    fn fits(self, packet: &Packet) -> bool {
        match self {
            Filter::All => true,
            Filter::Commands => packet.is_command(),
            Filter::Telemetry => !packet.is_command(),
            Filter::Verification => packet.kind == MessageKind::CommandReport,
            Filter::Damaged => packet.is_damaged(),
            Filter::Known => !packet.is_foreign,
            Filter::Unknown => packet.is_foreign,
        }
    }
}

type Selection = (Scope, Filter);

/// Packets that belong into the list, newest first.
fn list(ground: &Ground, (scope, filter): Selection) -> impl Iterator<Item = &Packet> {
    ground.packets.iter().rev().filter(move |p| scope.includes_any(p.app) && filter.fits(p))
}

#[derive(Clone, Copy)]
pub struct ListState {
    ctx: Ctx,
    pub filter: RwSignal<Filter>,
    pub chosen_scope: RwSignal<Scope>,
    scope: Signal<Scope>,
    /// What the rows were picked by. Anything else starts afresh.
    picked_by: StoredValue<Option<Selection>>,
    pub rows: RwSignal<Vec<Packet>>,
    pub chosen: RwSignal<Option<Packet>>,
    /// Shown instead of a packet.
    pub gap: RwSignal<Option<Gap>>,
    /// A link asked for something that is no longer stored.
    pub is_gone: RwSignal<bool>,
    /// The button was pressed, or a link led to a place in the past.
    pub is_paused: RwSignal<bool>,
    /// A person chose a packet.
    is_reading: RwSignal<bool>,
    pub is_pointed_at: RwSignal<bool>,
    /// Packets that came while the list waited.
    pub waiting: RwSignal<usize>,
    /// The second in which rows last came in.
    came: StoredValue<f64>,
    /// The first row that has been shown. Later packets are new to the user.
    first_seen: StoredValue<Option<u32>>,
}

impl ListState {
    pub fn new(ctx: Ctx, subsystem: Signal<Option<Subsystem>>) -> ListState {
        let chosen_scope = RwSignal::new(Scope::default());
        let state = ListState {
            ctx,
            filter: RwSignal::new(Filter::All),
            chosen_scope,
            scope: scope_of(subsystem, chosen_scope),
            picked_by: StoredValue::new(None),
            rows: RwSignal::new(vec![]),
            chosen: RwSignal::new(None),
            gap: RwSignal::new(None),
            is_gone: RwSignal::new(false),
            is_paused: RwSignal::new(false),
            is_reading: RwSignal::new(false),
            is_pointed_at: RwSignal::new(false),
            waiting: RwSignal::new(0),
            came: StoredValue::new(f64::NEG_INFINITY),
            first_seen: StoredValue::new(None),
        };
        Effect::new(move |_| {
            ctx.now.track();
            ctx.read(Topic::Packets, |_| ());
            state.update();
        });
        Effect::new(move |before: Option<u32>| {
            // Also told when nothing has changed, see `renew_listeners`.
            let number = ctx.session.get();
            if before.is_some_and(|before| before != number) {
                state.follow_session();
            }
            number
        });
        Effect::new(move |_| {
            state.rows.track();
            // Once the rows are in the page, but before they are drawn. A frame
            // later, they would jump first and glide then.
            leptos::task::spawn_local(async move {
                leptos::task::tick().await;
                state.slide();
            });
        });
        state
    }

    fn update(self) {
        let selection = (self.scope.get(), self.filter.get());
        let waits = [self.is_paused, self.is_reading, self.is_pointed_at].iter().any(|reason| reason.get());
        if self.picked_by.get_value() != Some(selection) {
            self.picked_by.set_value(Some(selection));
            self.start_afresh();
        } else if self.rows.with_untracked(Vec::is_empty) {
            self.take_newest();
        } else if waits || is_scrolled() {
            let first = self.rows.with_untracked(|rows| rows.first().map_or(0, |packet| packet.id));
            let newer =
                |ground: &Ground| list(ground, selection).take_while(|p| p.id > first).take(MOST_WAITING + 1).count();
            let waiting = self.ctx.peek(newer);
            if waiting != self.waiting.get_untracked() {
                self.waiting.set(waiting);
            }
        } else if self.came.get_value() != self.ctx.now.get_untracked()
            || self.ctx.link.with_untracked(|link| link.mode == Mode::Past)
        {
            self.take_newest();
        }
    }

    /// Fills the list. The newest packet is chosen if nothing is yet.
    fn take_newest(self) {
        let Some(selection) = self.picked_by.get_value() else { return };
        let newest: Vec<Packet> = self.ctx.peek(|ground| list(ground, selection).take(SHOWN).cloned().collect());
        let first = |rows: &[Packet]| rows.first().map(|packet| packet.id);
        if self.chosen.with_untracked(Option::is_none) && self.gap.with_untracked(Option::is_none) {
            self.chosen.set(newest.first().cloned());
        }
        if self.rows.with_untracked(|rows| first(rows)) != first(&newest) {
            self.came.set_value(self.ctx.now.get_untracked());
            self.rows.set(newest);
        }
        self.waiting.set(0);
    }

    /// Forgets what was chosen, because the list is about something else now.
    fn start_afresh(self) {
        [self.is_paused, self.is_reading, self.is_gone].iter().for_each(|flag| flag.set(false));
        self.chosen.set(None);
        self.gap.set(None);
        self.rows.set(vec![]);
        self.first_seen.set_value(None);
        self.take_newest();
    }

    /// The list begins anew in another session, where packets have other numbers.
    /// What someone reads stays open.
    fn follow_session(self) {
        let (chosen, is_reading) = (self.chosen.get_untracked(), self.is_reading.get_untracked());
        let is_paused = self.is_paused.get_untracked();
        self.start_afresh();
        self.is_paused.set(is_paused);
        if let Some(chosen) = chosen.filter(|_| is_reading || is_paused) {
            let is_same = |p: &&Packet| p.t == chosen.t && p.bytes == chosen.bytes;
            let same = self.ctx.peek(|ground| ground.packets.iter().rev().find(is_same).cloned());
            self.is_reading.set(is_reading);
            self.chosen.set(same.or(Some(chosen)));
        }
    }

    pub fn set_filter(self, filter: Filter) {
        self.picked_by.set_value(None);
        self.filter.set(filter);
    }

    /// Goes to the newest packets. What is chosen stays open.
    pub fn catch_up(self) {
        self.is_paused.set(false);
        self.is_reading.set(false);
        self.is_gone.set(false);
        self.take_newest();
        if let Some(frame) = browser::find(".packets .scroll") {
            let to = ScrollToOptions::new();
            to.set_top(0.0);
            to.set_behavior(if browser::prefers_calm() { ScrollBehavior::Auto } else { ScrollBehavior::Smooth });
            frame.scroll_to_with_scroll_to_options(&to);
        }
    }

    pub fn toggle_pause(self) {
        if self.is_paused.get_untracked() { self.catch_up() } else { self.is_paused.set(true) }
    }

    pub fn choose(self, packet: Packet) {
        self.is_reading.set(true);
        self.gap.set(None);
        self.chosen.set(Some(packet));
    }

    /// Shows the packets of an app around a packet or gap, and stays there.
    fn show_around(self, id: u32, app: Option<App>, filter: Filter) {
        self.chosen_scope.set(app.map(Scope::of_app).unwrap_or_default());
        self.filter.set(filter);
        let selection = (self.scope.get_untracked(), filter);
        self.picked_by.set_value(Some(selection));
        self.first_seen.set_value(None);
        self.is_gone.set(false);
        self.is_paused.set(true);
        self.rows.set(self.ctx.peek(|ground| {
            let newer = list(ground, selection).take_while(|p| p.id > id).count();
            let skipped = newer.saturating_sub(SHOWN / 2);
            list(ground, selection).skip(skipped).take(SHOWN).cloned().collect()
        }));
        let is_narrow = self.ctx.settings.is_narrow.get_untracked();
        set_timeout(move || reveal(is_narrow), Duration::from_millis(120));
    }

    pub fn show_packet(self, packet: Packet, filter: Filter) {
        self.show_around(packet.id, packet.app, filter);
        self.gap.set(None);
        self.chosen.set(Some(packet));
    }

    /// Shows what a link asks for, by its number.
    pub fn open(self, id: u32) {
        let (packet, gap) = self.ctx.peek(|g| (g.packets.get(id).cloned(), g.packets.gap(id).cloned()));
        match (packet, gap) {
            (Some(packet), _) => {
                let filter = if packet.is_damaged() { Filter::Damaged } else { Filter::All };
                self.show_packet(packet, filter);
            }
            (_, Some(gap)) => {
                self.show_around(id, Some(gap.app), Filter::All);
                self.chosen.set(None);
                self.gap.set(Some(gap));
            }
            _ => self.is_gone.set(true),
        }
    }

    /// Lets the rows start where they were before, and glide to where they are.
    fn slide(self) {
        let Some(first) = self.rows.try_with_untracked(|rows| rows.first().map(|packet| packet.id)) else { return };
        let Some(before) = self.first_seen.try_get_value() else { return };
        self.first_seen.set_value(first);
        let Some(before) = before.filter(|id| Some(*id) != first) else { return };
        let place = |selector: &str| browser::find(selector).map(|e| e.get_bounding_client_rect());
        let (Some(head), Some(now), Some(old)) = (
            place(".packets thead"),
            place(".packets tbody tr"),
            place(&format!(".packets tbody tr[data-id=\"{before}\"]")),
        ) else {
            return;
        };
        let Some(frame) = browser::find(".packets .scroll").and_then(|e| e.dyn_into::<HtmlElement>().ok()) else {
            return;
        };
        let _ = frame.style().set_property("--new", &format!("{}px", old.top() - now.top()));
        let _ = frame.style().set_property("--head", &format!("{}px", head.height()));
        // An animation starts anew only under another name.
        let is_other = frame.class_list().contains("came-a");
        let _ = frame.class_list().toggle_with_force("came-a", !is_other);
        let _ = frame.class_list().toggle_with_force("came-b", is_other);
    }
}

/// Whether the top of the list is out of sight, so that someone is reading
/// further down.
fn is_scrolled() -> bool {
    browser::find(".packets .scroll")
        .is_some_and(|frame| frame.scroll_top() > 4 || frame.get_bounding_client_rect().top() < 0.0)
}

/// Brings the chosen row into view. On a phone the details come after the list,
/// so go straight there.
fn reveal(is_narrow: bool) {
    if is_narrow {
        if let Some(details) = browser::find(".inspector") {
            details.scroll_into_view();
        }
        return;
    }
    let row = browser::find(".packets tr.on").or_else(|| browser::find(".packets tr.beside"));
    if let (Some(list), Some(row)) = (browser::find(".packets .scroll"), row) {
        let (frame, own) = (list.get_bounding_client_rect(), row.get_bounding_client_rect());
        let to_middle = own.top() - frame.top() - (frame.height() - own.height()) / 2.0;
        list.set_scroll_top(list.scroll_top() + to_middle as i32);
    }
}
