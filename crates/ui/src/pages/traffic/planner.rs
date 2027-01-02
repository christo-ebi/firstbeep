use firstbeep_core::mission::messages::report_key;
use firstbeep_core::mission::{Contents, Report, Subsystem, packets};
use firstbeep_core::traffic::{DownlinkPlan, PlanTotals, Route, rate_text, size_text};
use leptos::prelude::*;

use super::link::LinkCard;
use crate::browser;
use crate::components::{Choice, icon};
use crate::state::{Topic, use_ctx};

/// Choosing what to send, what to store and how often.
#[component]
pub fn Planner() -> impl IntoView {
    let ctx = use_ctx();
    let changed = ctx.traffic.plan;
    let current = ctx.memo(Topic::Activity, |ground| DownlinkPlan::current(&ground.report_periods));
    // The reports as they are now, until something is changed.
    let plan = Memo::new(move |_| changed.get().unwrap_or_else(|| current.get()));
    let totals = move |of: Memo<DownlinkPlan>| {
        ctx.memo(Topic::Values, move |ground| of.get().totals(&ground.traffic, ground.history.last_t()))
    };
    let (now, planned) = (totals(current), totals(plan));
    let edit = Callback::new(move |edit: Edit| {
        let mut new = plan.get_untracked();
        match edit {
            Edit::Route(report, route) => new.set_route(report, route),
            Edit::Period(report, period) => new.set_period(report, period),
        }
        changed.set(Some(new));
    });
    let file = move || browser::text_file(&plan.with(DownlinkPlan::to_csv));
    let subsystems =
        Subsystem::all().map(|subsystem| view! { <SubsystemReports subsystem=subsystem plan=plan on_edit=edit/> });
    view! {
        <p class="muted">
            "Choose for each report whether it is sent live, stored on board or switched off, and how often it is \
            made. The totals follow at once. This only calculates: nothing is sent to the spacecraft."
        </p>
        <div class="cols">
            <div class="main-col">
                <section class="card flush">
                    <header class="card-head">
                        <h2>"Reports"</h2>
                        <span class="grow"></span>
                        <button
                            type="button"
                            class="link"
                            disabled=move || changed.with(Option::is_none)
                            on:click=move |_| changed.set(None)
                        >
                            "Back to the present settings"
                        </button>
                        <a class="link" download="downlink-plan.csv" href=file>"Export CSV"</a>
                    </header>
                    <div class="scroll-x">
                        <table class="grid plan-table">
                            <thead>
                                <tr>
                                    <th>"Report"</th>
                                    <th>"Goes to"</th>
                                    <th>"Every"</th>
                                    <th class="r">"Rate"</th>
                                </tr>
                            </thead>
                            {subsystems.collect_view()}
                        </table>
                    </div>
                </section>
            </div>
            <aside class="side-col"><PlanSummary now=now planned=planned/><LinkCard planned=planned/></aside>
        </div>
    }
}

#[derive(Clone, Copy)]
enum Edit {
    Route(Report, Route),
    Period(Report, u32),
}

#[component]
fn SubsystemReports(subsystem: Subsystem, plan: Memo<DownlinkPlan>, on_edit: Callback<Edit>) -> impl IntoView {
    let reports = move || Report::all().filter(move |r| r.app.subsystem == subsystem);
    let sum = move || {
        let live = reports().filter(|r| plan.with(|p| p.get(*r).route) == Route::Downlink);
        plan.with(|p| live.map(|r| p.rate(r)).sum::<f64>())
    };
    view! {
        <tbody>
            <tr class="plan-subsystem">
                <th colspan="3">{subsystem.name}" "<small class="faint">{subsystem.origin.label()}</small></th>
                <th class="r num">{move || rate_text(sum())}</th>
            </tr>
            {reports().map(|report| view! { <ReportRow report=report plan=plan on_edit=on_edit/> }).collect_view()}
        </tbody>
    }
}

#[component]
fn ReportRow(report: Report, plan: Memo<DownlinkPlan>, on_edit: Callback<Edit>) -> impl IntoView {
    let planned = Memo::new(move |_| plan.with(|p| p.get(report)));
    let rate = Memo::new(move |_| plan.with(|p| p.rate(report)));
    let route = move |to: Route| {
        let is_on = Signal::derive(move || planned.get().route == to);
        let choose = move || on_edit.run(Edit::Route(report, to));
        view! { <Choice is_on=is_on on_choose=choose>{to.label()}</Choice> }
    };
    let type_period = move |e| {
        // Anything that is not a number leaves the plan as it is.
        match event_target_value(&e).trim().parse::<u32>() {
            Ok(period) => on_edit.run(Edit::Period(report, period)),
            // What does not count must not stay in the field.
            Err(_) => {
                event_target::<web_sys::HtmlInputElement>(&e).set_value(&planned.get_untracked().period.to_string())
            }
        }
    };
    let content = match report.contents {
        Contents::Values { slots, .. } => format!("{} parameters", slots.len()),
        Contents::Block { bytes, .. } => format!("{bytes} bytes"),
        Contents::Text => "A text".into(),
    };
    let label = packets().label(&report_key(report));
    let name = format!("{} {}", report.app.label(), report.name);
    view! {
        <tr class:done=move || planned.get().route == Route::Off>
            <td>
                <b>{report.name}</b>
                <small class="mono">{format!("{} · {label} · {content}", report.app.label())}</small>
            </td>
            <td>
                <div class="seg small" role="group" aria-label=format!("Where {name} goes")>
                    {Route::ALL.map(route).into_iter().collect_view()}
                </div>
            </td>
            <td>
                <span class="num-in narrow">
                    <input
                        type="text"
                        inputmode="numeric"
                        aria-label=format!("Seconds between two of {name}")
                        prop:value=move || planned.get().period.to_string()
                        on:change=type_period
                    />
                    <em>"s"</em>
                </span>
            </td>
            <td class="r num value">{move || rate_text(rate.get())}</td>
        </tr>
    }
}

/// What the plan costs, beside what is sent now.
#[component]
fn PlanSummary(now: Memo<PlanTotals>, planned: Memo<PlanTotals>) -> impl IntoView {
    let change = move || {
        let (now, planned) = (now.get().downlink, planned.get().downlink);
        let percent = (planned / now.max(1.0) - 1.0) * 100.0;
        let (class, symbol) = if percent <= 0.0 { ("ok-text", "fall") } else { ("warn-text", "rise") };
        (percent.abs() >= 0.05).then(|| {
            let text = format!("{}{:.1}%", if percent > 0.0 { "+" } else { "−" }, percent.abs());
            view! { <span class=format!("num {class}")>{icon(symbol)}{text}</span> }
        })
    };
    let row = move |label: &'static str, value: Signal<String>| {
        view! { <div class="kv"><span>{label}</span><b class="num">{move || value.get()}</b></div> }
    };
    let live = Signal::derive(move || rate_text(now.get().downlink));
    let other = Signal::derive(move || rate_text(planned.get().unplanned));
    let stored = Signal::derive(move || size_text(planned.get().stored_per_day));
    let per_day = Signal::derive(move || size_text(planned.get().downlink / 8.0 * 86_400.0));
    view! {
        <section class="card plan-summary">
            <h2>"This plan"</h2>
            <p class="figure">
                <span class="muted">"Sent live"</span>
                <strong class="num">{move || rate_text(planned.get().downlink)}</strong>
                {change}
            </p>
            {row("Now", live)}
            {row("Events and answers, as measured", other)}
            {row("Sent live per day", per_day)}
            {row("Stored on board per day", stored)}
        </section>
    }
}
