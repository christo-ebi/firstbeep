use leptos::html::Div;
use leptos::prelude::*;

use super::Tool;
use crate::charts::view::ChartView;
use crate::components::{Choice, TickRow, icon, place_popover};
use crate::state::extras::{EARLIER, Extra};
use crate::state::use_ctx;

const SHOWN: [(Extra, &str, &str); 5] = [
    (Extra::Fit, "Fit the line", "Uses the whole height for the line. Limits can be out of sight"),
    (Extra::Extremes, "Low and high", "Marks the lowest and the highest value in view"),
    (Extra::Switches, "Modes and switches", "What was on, below the chart"),
    (Extra::Overview, "Overview", "All there is on record. Drag to move through it"),
    (Extra::Earlier, "Earlier time", "The same value from before, in grey"),
];

const TOOLS: [(Tool, &str, &str); 3] = [
    (Tool::Measure, "Measure", "Drag over the chart: time, change, low, average and high"),
    (Tool::Trial, "Try a limit", "How often would another limit have warned?"),
    (Tool::Frequency, "Frequency", "Does the value swing in a rhythm?"),
];

/// One button for everything that a chart does not show by itself.
#[component]
pub fn MoreMenu(
    view: ChartView,
    /// A single line is shown, which the tools need.
    is_single: Signal<bool>,
) -> impl IntoView {
    let extras = use_ctx().settings.extras;
    let popover = NodeRef::<Div>::new();
    let is_used = Memo::new(move |_| extras.get().count() > 0 || view.tool.get() != Tool::None);
    let text = |name: &'static str, about: &'static str| {
        view! { <span class="grow"><b>{name}</b><small>{about}</small></span> }
    };
    let extra = move |(extra, name, about): (Extra, &'static str, &'static str)| {
        let is_on = Signal::derive(move || extras.get().has(extra));
        view! {
            <TickRow is_on=is_on on_toggle=move || extras.update(|own| own.toggle(extra))>{text(name, about)}</TickRow>
        }
    };
    let tool = move |(tool, name, about): (Tool, &'static str, &'static str)| {
        let is_on = Signal::derive(move || view.tool.get() == tool);
        let needs_one = tool != Tool::Measure;
        let toggle = move || view.use_tool(if is_on.get_untracked() { Tool::None } else { tool });
        let disabled = Signal::derive(move || needs_one && !is_single.get());
        view! { <TickRow is_on=is_on on_toggle=toggle disabled=disabled>{text(name, about)}</TickRow> }
    };
    let earlier = move |(minutes, name): (u16, &'static str)| {
        let is_on = Signal::derive(move || extras.get().earlier == minutes);
        view! { <Choice is_on=is_on on_choose=move || extras.update(|own| own.earlier = minutes)>{name}</Choice> }
    };
    view! {
        <button
            type="button"
            class="btn icon-only more-btn"
            class:used=is_used
            popovertarget="more-menu"
            aria-label="More on this chart"
            title="More: measure, low and high, switches, overview and others"
            on:click=move |e| place_popover(&e, &popover)
        >
            {icon("more")}
        </button>
        <div node_ref=popover id="more-menu" popover="auto" class="pop marks-pop more-pop">
            <div role="group" aria-label="Show">
                <small class="group-name">"Show"</small>
                {SHOWN.map(extra).collect_view()}
                <Show when=move || extras.get().has(Extra::Earlier)>
                    <div class="seg" role="group" aria-label="How much earlier">
                        {EARLIER.map(earlier).collect_view()}
                    </div>
                </Show>
            </div>
            <hr/>
            <div role="group" aria-label="Tools">
                <small class="group-name">"Tools"</small>{TOOLS.map(tool).collect_view()}
            </div>
        </div>
    }
}
