//! Traffic: which message, app and subsystem uses the link, and what to send.
//!
//! - this file: the page, its filters and the totals
//! - `time`: how long, and up to when
//! - `chart`: rates over time, stacked by subsystem, app or message
//! - `table`: the same as numbers, with export and snapshots
//! - `details`: where the bytes of one message go
//! - `advice`: messages worth a look
//! - `planner`: choosing what to downlink and store
//! - `link`: the radio link that it all has to fit on

mod advice;
mod chart;
mod details;
mod link;
mod planner;
mod table;
mod time;

use firstbeep_core::mission::{Scope, Subsystem};
use firstbeep_core::proto::Direction;
use firstbeep_core::traffic::{Group, MessageTraffic, Stream, TrafficView, Usage, Window, rate_text};
use leptos::prelude::*;
use leptos_router::hooks::use_query_map;

use crate::components::{Choice, Help, PageHead, ScopePills};
use crate::folder::in_folder;
use crate::state::{Ctx, Topic, use_ctx};
use advice::Advice;
use chart::TrafficChart;
use details::MessageDetails;
use planner::Planner;
use table::TrafficTable;
use time::NotLive;

#[component]
pub fn TrafficPage() -> impl IntoView {
    let query = use_query_map();
    let is_plan = Memo::new(move |_| query.with(|q| q.get("view")).as_deref() == Some("plan"));
    let tab = move |to_plan: bool, address: &'static str, label: &'static str| {
        let class = move || if is_plan.get() == to_plan { "on" } else { "" };
        view! { <a href=in_folder(address) data-noscroll="true" class=class>{label}</a> }
    };
    let text = "Which message, app and subsystem uses the link, and how much of it is overhead.";
    view! {
        <div class="page">
            <PageHead title="Traffic" text=text/>
            <nav class="tabs" aria-label="Traffic sections">
                {tab(false, "/traffic", "Measured")} {tab(true, "/traffic?view=plan", "Plan the downlink")}
            </nav>
            <Show when=move || is_plan.get() fallback=|| view! { <Measured/> }><Planner/></Show>
        </div>
    }
}

/// What the measured part of the page shows.
#[derive(Clone, Copy)]
struct Filters {
    ctx: Ctx,
    direction: RwSignal<Direction>,
    window: RwSignal<Window>,
    /// When the time that is shown ends. None is the present.
    end: RwSignal<Option<f64>>,
    scope: RwSignal<Scope>,
    /// Message whose details are shown.
    selected: RwSignal<Option<Stream>>,
}

impl Filters {
    fn new(ctx: Ctx) -> Filters {
        Filters {
            ctx,
            direction: RwSignal::new(Direction::Telemetry),
            window: RwSignal::new(Window::FiveMinutes),
            end: RwSignal::new(None),
            scope: RwSignal::new(Scope::default()),
            selected: RwSignal::new(None),
        }
    }

    /// Whether a message is counted, as the filters are now.
    fn keeps(self) -> impl Fn(&MessageTraffic) -> bool + Copy {
        let (direction, scope) = (self.direction.get(), self.scope.get());
        move |m: &MessageTraffic| m.stream.direction() == direction && scope.includes_any(m.app)
    }

    /// Works something out from the traffic, once a second.
    fn memo<T: PartialEq + Send + Sync + 'static>(
        self,
        read: impl Fn(&TrafficView, Filters) -> T + Send + Sync + 'static,
    ) -> Memo<T> {
        self.ctx.memo(Topic::Values, move |ground| read(&self.view(ground), self))
    }
}

#[component]
fn Measured() -> impl IntoView {
    let filters = Filters::new(use_ctx());
    view! {
        <FilterBar filters=filters/>
        <NotLive filters=filters/>
        <Totals filters=filters/>
        <div class="cols">
            <div class="main-col"><TrafficChart filters=filters/><TrafficTable filters=filters/></div>
            <aside class="side-col"><MessageDetails filters=filters/><Advice filters=filters/></aside>
        </div>
    }
}

#[component]
fn FilterBar(filters: Filters) -> impl IntoView {
    let direction = move |(to, label): (Direction, &'static str)| {
        let is_on = Signal::derive(move || filters.direction.get() == to);
        let choose = move || {
            filters.direction.set(to);
            filters.selected.set(None);
        };
        view! { <Choice is_on=is_on on_choose=choose>{label}</Choice> }
    };
    let window = move |to: Window| {
        let is_on = Signal::derive(move || filters.window.get() == to);
        view! { <Choice is_on=is_on on_choose=move || filters.show(to)>{to.label()}</Choice> }
    };
    let directions = [(Direction::Telemetry, "Downlink (TM)"), (Direction::Command, "Uplink (TC)")];
    view! {
        <div class="filters">
            <div class="seg" role="group" aria-label="Direction">
                {directions.map(direction).into_iter().collect_view()}
            </div>
            <div class="seg" role="group" aria-label="Time">{Window::ALL.map(window).into_iter().collect_view()}</div>
            <ScopePills chosen=filters.scope subsystem=None/>
        </div>
    }
}

/// The most important numbers of the chosen direction and time.
#[component]
fn Totals(filters: Filters) -> impl IntoView {
    let totals = filters.memo(|view, filters| {
        let keep = filters.keeps();
        let rows = view.rows(Group::Message, keep);
        let sum = rows.iter().map(|row| row.usage).fold(Usage::default(), Usage::plus);
        (sum, view.peak(filters.direction.get()))
    });
    let number = move |value: fn(Usage, f64) -> String| {
        move || {
            let (usage, peak) = totals.get();
            value(usage, peak)
        }
    };
    let peak_note = move || match filters.window.get() {
        Window::OneMinute | Window::FiveMinutes | Window::FifteenMinutes => "in the busiest second, all subsystems",
        Window::OneHour | Window::OneDay => "in the busiest minute, all subsystems",
    };
    let packets = move || format!("{:.1} packets a second", totals.get().0.packet_rate());
    let size = move || format!("{:.0} bytes per packet", totals.get().0.packet_size());
    view! {
        <section class="traffic-totals" aria-label="Totals">
            <Figure label="Average rate" note=Signal::derive(packets)>{number(|u, _| rate_text(u.rate()))}</Figure>
            <Figure label="Peak rate" note=Signal::derive(move || peak_note().to_string())>
                {number(|_, peak| rate_text(peak))}
            </Figure>
            <Figure label="Overhead" note=Signal::derive(size)>
                {number(|u, _| format!("{:.0}%", u.overhead_share() * 100.0))}
            </Figure>
            <p class="muted">
                "Counted here: packets that cross the ground link, headers and checksum included. "
                <Help id="help-traffic" title="What is counted">
                    <p>"Every packet sent and received, with all its bytes. Overhead is everything except values."</p>
                    <p>
                        "Traffic between subsystems on board does not cross this link, so it cannot be seen here. Frames \
                        and coding of the radio link can be added under “Plan the downlink”."
                    </p>
                    <p>
                        "Damaged packets used the link too. They have a line of their own, because their header may \
                        be wrong. Missing packets are not counted."
                    </p>
                </Help>
            </p>
        </section>
    }
}

#[component]
fn Figure(label: &'static str, note: Signal<String>, children: Children) -> impl IntoView {
    view! {
        <div class="figure">
            <span class="muted">{label}</span>
            <strong class="num">{children()}</strong>
            <small class="faint">{move || note.get()}</small>
        </div>
    }
}

/// Colour of a subsystem, the same everywhere on this page.
fn subsystem_colour(subsystem: Subsystem) -> usize {
    Subsystem::all().position(|u| u == subsystem).unwrap_or(0)
}
