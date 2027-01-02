use std::time::Duration;

use firstbeep_core::mission::{Param, Subsystem};
use leptos::prelude::*;
use leptos_router::NavigateOptions;
use leptos_router::hooks::{use_navigate, use_query_map};

use super::extras::{Frequency, Measured, Overview, Switches, Tool, TrialPanel};
use super::headline::Headline;
use super::marks_menu::MarksLegend;
use super::numbers::Numbers;
use super::scale::has_own_scales;
use super::table::ChartTable;
use super::time_chart::TimeChart;
use super::toolbar::Toolbar;
use super::view::ChartView;
use crate::browser;
use crate::components::{Choice, go_to_param, icon};
use crate::folder::in_folder;
use crate::state::extras::Extra;
use crate::state::series::LEAD_COLOUR;
use crate::state::{ChartLine, use_ctx};

/// The address of a page with the moment it shows, `t=`.
pub fn address_with_moment(path: &str, search: &str, moment: Option<f64>) -> String {
    let others = search.trim_start_matches('?').split('&').filter(|part| !part.is_empty() && !part.starts_with("t="));
    let mut parts: Vec<String> = others.map(str::to_string).collect();
    parts.extend(moment.map(|t| format!("t={t:.0}")));
    if parts.is_empty() { path.into() } else { format!("{path}?{}", parts.join("&")) }
}

/// Shows the moment in the address, and keeps the address in step.
fn follow_address(view: ChartView) {
    let query = use_query_map();
    let navigate = StoredValue::new_local(use_navigate());
    Effect::new(move |_| {
        let moment = query.with(|q| q.get("t")).and_then(|t| t.parse::<f64>().ok()).filter(|t| t.is_finite());
        if let Some(t) = moment.filter(|t| view.moment.get_untracked() != Some(*t)) {
            view.jump_to(t);
        }
    });
    Effect::new(move |_| {
        let wanted = view.moment.get();
        let (page, _) = browser::address();
        let update = move || {
            let (path, search) = browser::address();
            if path != page || view.moment.try_get_untracked() != Some(wanted) {
                return;
            }
            let address = address_with_moment(&path, &search, wanted);
            if address != format!("{path}{search}") {
                let options = NavigateOptions { replace: true, scroll: false, ..Default::default() };
                navigate.try_with_value(|go| go(&address, options));
            }
        };
        // Only once the browser has recorded the page itself.
        set_timeout(update, Duration::from_millis(200));
    });
}

/// A chart with its heading, toolbar, legend and numbers. On subsystem pages it
/// leads with one parameter; on the Compare page there is no lead.
#[component]
pub fn ChartCard(#[prop(into)] lead: Signal<Option<Param>>, extras: RwSignal<Vec<ChartLine>>) -> impl IntoView {
    let ctx = use_ctx();
    let view = ChartView::new(ctx);
    follow_address(view);
    let shows_table = RwSignal::new(false);
    let is_full_screen = RwSignal::new(false);
    let is_overlaid = RwSignal::new(false);

    let lines = Memo::new(move |_| {
        let lead = lead.get();
        let first = lead.map(|param| ChartLine { param, colour: LEAD_COLOUR });
        let others = extras.get().into_iter().filter(|line| Some(line.param) != lead);
        first.into_iter().chain(others).collect::<Vec<_>>()
    });
    // Comparing a parameter with itself says nothing.
    Effect::new(move |_| {
        let lead = lead.get();
        if extras.with(|e| e.iter().any(|line| Some(line.param) == lead)) {
            extras.update(|e| e.retain(|line| Some(line.param) != lead));
        }
    });
    let escape = window_event_listener(leptos::ev::keydown, move |e| {
        if e.key() == "Escape" {
            is_full_screen.set(false);
        }
    });
    on_cleanup(move || escape.remove());

    let has_several = Memo::new(move |_| lines.with(|l| l.len() > 1));
    let subsystems =
        Signal::derive(move || lines.with(|l| l.iter().map(|x| x.param.app.subsystem).collect::<Vec<Subsystem>>()));
    let shows_one_plot = move || !shows_table.get() && (is_overlaid.get() || !has_several.get());
    let single = move || lead.get().filter(|_| !has_several.get());
    view! {
        <section class="card flush chart-card" class:full=move || is_full_screen.get()>
            {move || lead.get().map(|param| view! { <Headline param=param view=view subsystems=subsystems/> })}
            <div class="chart-area" class:over=shows_one_plot>
                <Toolbar
                    view=view
                    subsystems=subsystems
                    lead=lead
                    extras=extras
                    shows_table=shows_table
                    is_full_screen=is_full_screen
                    is_single=Signal::derive(move || !has_several.get())
                />
                <Show
                    when=move || !shows_table.get()
                    fallback=move || view! { <ChartTable lines=lines view=view/> }
                >
                    <Show
                        when=move || has_several.get() && !is_overlaid.get()
                        fallback=move || view! { <TimeChart lines=lines view=view/> }
                    >
                        <Stack lines=lines view=view lead=lead extras=extras/>
                    </Show>
                </Show>
            </div>
            <Below lines=lines view=view subsystems=subsystems/>
            <Show when=move || has_several.get()>
                <CompareBar lines=lines view=view lead=lead extras=extras is_overlaid=is_overlaid/>
            </Show>
            <MarksLegend/>
            {move || single().map(|param| view! { <Numbers param=param view=view/> })}
        </section>
    }
}

/// What was asked for beyond the usual, below the chart.
#[component]
fn Below(lines: Memo<Vec<ChartLine>>, view: ChartView, subsystems: Signal<Vec<Subsystem>>) -> impl IntoView {
    let extras = use_ctx().settings.extras;
    let has = move |extra: Extra| Memo::new(move |_| extras.get().has(extra));
    let (has_switches, has_overview) = (has(Extra::Switches), has(Extra::Overview));
    let first = Memo::new(move |_| lines.with(|lines| lines.first().map(|line| line.param)));
    let single = Memo::new(move |_| first.get().filter(|_| lines.with(|lines| lines.len() == 1)));
    // These tools are about one line.
    Effect::new(move |_| {
        if single.get().is_none() && matches!(view.tool.get(), Tool::Trial | Tool::Frequency) {
            view.use_tool(Tool::None);
        }
    });
    let tool = move || match (view.tool.get(), single.get()) {
        (Tool::Measure, _) => view! { <Measured lines=lines view=view/> }.into_any(),
        (Tool::Trial, Some(param)) => view! { <TrialPanel param=param view=view/> }.into_any(),
        (Tool::Frequency, Some(param)) => view! { <Frequency param=param view=view/> }.into_any(),
        _ => ().into_any(),
    };
    view! {
        <Show when=move || has_switches.get()><Switches subsystems=subsystems view=view/></Show>
        {move || first.get().filter(|_| has_overview.get()).map(|param| view! { <Overview param=param view=view/> })}
        {tool}
    }
}

/// One chart per line, below each other, sharing the time axis.
#[component]
fn Stack(
    lines: Memo<Vec<ChartLine>>,
    view: ChartView,
    lead: Signal<Option<Param>>,
    extras: RwSignal<Vec<ChartLine>>,
) -> impl IntoView {
    let item = move |(i, line): (usize, ChartLine)| {
        let own = Signal::derive(move || vec![line]);
        // Only the first has the toolbar above it, and the packet bars.
        view! {
            <div class="stack-item">
                <div class="stack-title"><LineChip line=line lead=lead extras=extras has_colour=false/></div>
                <TimeChart lines=own view=view is_compact={i > 0}/>
            </div>
        }
    };
    move || lines.get().into_iter().enumerate().map(item).collect_view()
}

/// Name, live value and remove button for one line.
#[component]
fn LineChip(
    line: ChartLine,
    lead: Signal<Option<Param>>,
    extras: RwSignal<Vec<ChartLine>>,
    has_colour: bool,
) -> impl IntoView {
    let param = line.param;
    let value = use_ctx().live_value(param);
    let go = go_to_param();
    let remove = move |_| extras.update(|e| e.retain(|other| other.param != param));
    view! {
        <span class="series">
            {has_colour.then(|| view! { <i class=format!("key s{}", line.colour)></i> })}
            <button
                type="button"
                class="series-name"
                title="Open this parameter"
                on:click=move |_| go.run((param, false))
            >
                <b>{param.name}</b><small class="mono">{param.app.subsystem.key}</small>
            </button>
            <span class="num">{move || param.text(value.get())}</span>
            <Show when=move || lead.get() != Some(param)>
                <button
                    type="button"
                    class="icon-btn small"
                    aria-label=format!("Remove {}", param.name)
                    on:click=remove
                >
                    {icon("close")}
                </button>
            </Show>
        </span>
    }
}

/// Below a chart with several lines: how they are laid out, and their names.
#[component]
fn CompareBar(
    lines: Memo<Vec<ChartLine>>,
    view: ChartView,
    lead: Signal<Option<Param>>,
    extras: RwSignal<Vec<ChartLine>>,
    is_overlaid: RwSignal<bool>,
) -> impl IntoView {
    let ctx = use_ctx();
    let names = move || {
        let chip = |line| view! { <LineChip line=line lead=lead extras=extras has_colour=true/> };
        is_overlaid.get().then(|| {
            view! { <div class="series-list">{lines.get().into_iter().map(chip).collect_view()}</div> }
        })
    };
    let compare = move || in_folder(&address_with_moment("/compare", "", view.moment.get()));
    view! {
        <div class="compare-bar">
            <div class="seg" role="group" aria-label="Layout">
                <Choice is_on=Signal::derive(move || !is_overlaid.get()) on_choose=move || is_overlaid.set(false)>
                    "Stacked"
                </Choice>
                <Choice is_on=is_overlaid on_choose=move || is_overlaid.set(true)>"Overlaid"</Choice>
            </div>
            {names}
            <Show when=move || is_overlaid.get() && lines.with(|l| has_own_scales(l))>
                <p class="faint">
                    "These have different units, so each line is scaled to its own range. Compare shapes and timing \
                    here, and read values from the names or by pointing."
                </p>
            </Show>
            <Show when=move || lead.get().is_some()>
                <a href=compare class="link" on:click=move |_| ctx.compare.set(lines.get_untracked())>
                    "Open in Compare"
                </a>
            </Show>
        </div>
    }
}

#[cfg(test)]
mod tests {
    use super::address_with_moment;

    #[test]
    fn the_address_carries_the_moment() {
        let address = |search, moment| address_with_moment("/compare", search, moment);
        assert_eq!(address("?p=EPS.BUS_V:0&t=5", Some(9.0)), "/compare?p=EPS.BUS_V:0&t=9");
        assert_eq!((address("?t=5", None), address("", Some(7.0))), ("/compare".into(), "/compare?t=7".into()));
    }
}
