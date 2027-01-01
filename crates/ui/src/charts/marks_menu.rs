use firstbeep_core::ground::EventKind;
use firstbeep_core::mission::Subsystem;
use leptos::html::Div;
use leptos::prelude::*;

use super::view::ChartView;
use crate::components::{Choice, TickRow, event_symbol, icon, place_popover, severity_class};
use crate::state::{Marks, Topic, use_ctx};

/// Chooses which events, and whether commands, are marked on charts. The choice
/// is shared by every chart and remembered.
#[component]
pub fn MarksMenu(#[prop(into)] subsystems: Signal<Vec<Subsystem>>, view: ChartView) -> impl IntoView {
    let ctx = use_ctx();
    let marks = ctx.settings.marks;
    let popover = NodeRef::<Div>::new();
    let shows = move |what: Marks| Signal::derive(move || marks.get().shows(what));
    let toggle = move |what: Marks| move || marks.update(|m| m.toggle(what));
    // How many are in view, so that an empty chart is no surprise.
    let in_view = move |kind: EventKind| {
        ctx.memo(Topic::Values, move |ground| {
            let (from, to) = view.window.get().edges(ground.history.last_t());
            let subsystems = subsystems.get();
            let every = marks.get().shows(Marks::EVERY_SUBSYSTEM);
            let fits = |e: &&firstbeep_core::ground::Event| {
                EventKind::of(e) == kind
                    && e.t >= from
                    && e.t <= to
                    && (every || e.app.is_some_and(|a| subsystems.contains(&a.subsystem)))
            };
            ground.events.iter().filter(fits).count()
        })
    };
    let kinds = StoredValue::new([EventKind::from_subsystems(), EventKind::ground_checks()].concat());
    let shown = Memo::new(move |_| {
        let marks = marks.get();
        kinds.with_value(|kinds| kinds.iter().filter(|kind| marks.shows(Marks::of(**kind))).count())
    });
    let total = kinds.with_value(Vec::len);
    let count = move || match shown.get() {
        0 => "off".to_string(),
        n if n == total => "all".into(),
        n => n.to_string(),
    };
    let show_all = move || {
        marks.update(|marks| kinds.with_value(|kinds| kinds.iter().for_each(|kind| marks.show(Marks::of(*kind)))));
    };
    let kind_row = move |kind: EventKind| {
        let count = in_view(kind);
        view! {
            <TickRow is_on=shows(Marks::of(kind)) on_toggle=toggle(Marks::of(kind))>
                <span class="grow">{kind.name()}</span>
                <small class="num faint">{move || format!("{} in view", count.get())}</small>
                {symbol(kind)}
            </TickRow>
        }
    };
    let group = move |name: &'static str, kinds: Vec<EventKind>| {
        view! {
            <div role="group" aria-label=name>
                <small class="group-name">{name}</small>{kinds.into_iter().map(kind_row).collect_view()}
            </div>
        }
    };
    let is_shown = move |count: usize| Signal::derive(move || shown.get() == count);
    view! {
        <button
            type="button"
            class="btn"
            popovertarget="marks-menu"
            title="Choose what is marked on the charts"
            on:click=move |e| place_popover(&e, &popover)
        >
            "Events"<em class="count">{count}</em>{icon("down")}
        </button>
        <div node_ref=popover id="marks-menu" popover="auto" class="pop marks-pop">
            <div class="row">
                <b>"Events on charts"</b>
                <span class="seg">
                    <Choice is_on=is_shown(total) on_choose=show_all>"All"</Choice>
                    <Choice is_on=is_shown(0) on_choose=move || marks.update(Marks::hide_events)>"None"</Choice>
                </span>
            </div>
            {group("On board", EventKind::from_subsystems())}
            {group("Ground checks", EventKind::ground_checks())}
            <hr/>
            <div>
                <TickRow is_on=shows(Marks::EVERY_SUBSYSTEM) on_toggle=toggle(Marks::EVERY_SUBSYSTEM)>
                    <span class="grow">"Events from every subsystem"</span>
                </TickRow>
                <TickRow is_on=shows(Marks::COMMANDS) on_toggle=toggle(Marks::COMMANDS)>
                    <span class="grow">"Commands (TC)"</span>
                </TickRow>
            </div>
        </div>
    }
}

fn symbol(kind: EventKind) -> impl IntoView {
    view! { <span class=format!("sev {}-text", severity_class(kind.level))>{icon(event_symbol(kind))}</span> }
}

/// Explains the marks below a chart.
#[component]
pub fn MarksLegend() -> impl IntoView {
    let ctx = use_ctx();
    let marks = move || ctx.settings.marks.get();
    let commands = move || {
        let key = || view! { <span class="tc-key">"TC"</span><span>"Command to any subsystem"</span> };
        marks().shows(Marks::COMMANDS).then(key)
    };
    let events = move || {
        let key = |kind: EventKind| {
            let what = if kind.from_ground { "ground check" } else { "event" };
            view! { <span class="ev-key">{symbol(kind)}{format!("{} {what}", kind.name())}</span> }
        };
        let kinds = [EventKind::from_subsystems(), EventKind::ground_checks()].concat();
        kinds.into_iter().filter(|kind| marks().shows(Marks::of(*kind))).map(key).collect_view()
    };
    view! {
        <p class="legend bars-legend">
            <span><i class="sw rx"></i>"Packets received"</span>
            <span><i class="sw bad"></i>"Damaged"</span>
            <span><i class="sw alarm"></i>"Missing"</span>
            {commands}{events}
            <span class="hint">"Click a damaged or missing mark to inspect it"</span>
            <span class="hint">"Drag to zoom, Ctrl + scroll to zoom in place, double-click to reset"</span>
            <span class="hint touch">
                "Tap a damaged or missing mark to inspect it. Pinch to zoom, swipe to move"
            </span>
        </p>
    }
}
