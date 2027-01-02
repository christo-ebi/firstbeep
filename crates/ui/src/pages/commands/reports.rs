//! What was reported about a command: its stages one after the other, and the
//! timing of the recent ones side by side.

use firstbeep_core::ground::{Outcome, SentCommand, TIMEOUT};
use firstbeep_core::mission::messages::{stage_label, stage_report_name, verification_name};
use firstbeep_core::mission::{Scope, packets};
use firstbeep_core::proto::Stage;
use leptos::prelude::*;

use crate::components::{ReportsHelp, TimeLink, destination, icon, outcome_class};
use crate::state::{Topic, use_ctx};

/// Commands compared with each other.
const RECENT: usize = 8;

#[component]
pub fn StatusReports(scope: Signal<Scope>) -> impl IntoView {
    let recent = use_ctx().memo(Topic::Activity, move |ground| {
        let scope = scope.get();
        let ours = ground.commands.iter().rev().filter(|c| c.left_the_ground() && scope.includes(c.app));
        ours.take(RECENT).cloned().collect::<Vec<_>>()
    });
    // Follows the newest command, unless an older one was picked.
    let picked = RwSignal::new(None::<u32>);
    let newest = Memo::new(move |_| recent.with(|r| r.first().map(|c| c.id)));
    Effect::new(move |_| {
        newest.track();
        picked.set(None);
    });
    let shown =
        Memo::new(move |_| recent.with(|r| r.iter().find(|c| Some(c.id) == picked.get()).or(r.first()).cloned()));
    let nothing =
        || view! { <p class="muted">"No commands sent yet. Reports appear here as soon as you send one."</p> };
    view! {
        <section class="card reports">
            <header class="row">
                <h2>"TC status reports "<ReportsHelp id="help-reports"/></h2>
                <span class="tag plain mono">{verification_name()}</span>
            </header>
            <Show when=move || shown.with(Option::is_some) fallback=nothing>
                {move || shown.get().map(|sent| view! { <Journey sent=sent/> })}
                <Comparison recent=recent shown=shown picked=picked/>
                <Totals recent=recent/>
            </Show>
        </section>
    }
}

/// The stages of one command, joined by lines that show the time between them.
#[component]
fn Journey(sent: SentCommand) -> impl IntoView {
    let mut before = sent.t;
    let mut steps = vec![];
    let stages = packets().capabilities().stages;
    for &stage in stages {
        steps.push(journey_step(&sent, stage, before));
        before = sent.stages.get(stage).map_or(before, |report| report.t);
    }
    let class = outcome_class(sent.outcome);
    let dots = if sent.outcome == Outcome::Running { " …" } else { "" };
    view! {
        <div class=format!("journey {class}")>
            <div class="row">
                <div class="grow">
                    <b>{sent.title()}</b>
                    <p class="mono muted wrap">{format!("TC {}  {}", sent.count, sent.text)}</p>
                    <p class="muted to">{destination(&sent)}</p>
                </div>
                <TimeLink t=sent.t param=sent.shows()/>
            </div>
            <ol style=format!("--steps:{}", stages.len())>{steps.into_iter().collect_view()}</ol>
            <p class=format!("outcome {class}-text") role="status">{sent.summary()}{dots}</p>
        </div>
    }
}

fn journey_step(sent: &SentCommand, stage: Stage, before: f64) -> impl IntoView + use<> {
    let is_next = sent.next_stage() == Some(stage);
    let name = |ok| stage_report_name(stage, ok).to_string();
    let after = |t: f64| format!("+{:.2} s", t - before);
    let (class, sign, report, time) = match (sent.stages.get(stage), sent.outcome) {
        (Some(r), _) if r.ok => ("ok", icon("ok").into_any(), name(true), after(r.t)),
        (Some(r), _) => ("alarm", icon("close").into_any(), name(false), after(r.t)),
        (None, Outcome::Running) if is_next => {
            ("wait", view! { <i class="spin"></i> }.into_any(), name(true), "Waiting".into())
        }
        (None, Outcome::TimedOut) if is_next => {
            ("warn", icon("stale").into_any(), "No report".into(), format!("{TIMEOUT:.0} s limit"))
        }
        (None, _) if !sent.ack.asks(stage) => ("skip", ().into_any(), "Not asked for".into(), String::new()),
        (None, _) => ("idle", ().into_any(), "—".into(), String::new()),
    };
    let was_refused = sent.stages.get(stage).is_some_and(|r| !r.ok) && stage <= Stage::Started;
    let label = if was_refused { "Refused" } else { stage_label(stage) };
    view! {
        <li class=class>
            <span class="node">{sign}</span>
            <b>{label}</b><small class="mono">{report}</small><small class="num">{time}</small>
        </li>
    }
}

/// End of the time axis: the slowest answered command, rounded up to half a
/// second.
fn axis_end(recent: &[SentCommand]) -> f64 {
    let duration = |sent: &SentCommand| {
        let mut reports = Stage::ALL.into_iter().filter_map(|stage| *sent.stages.get(stage));
        reports.next_back().map(|report| report.t - sent.t)
    };
    let slowest = recent.iter().filter_map(duration).fold(1.0, f64::max);
    (slowest * 2.0).ceil() / 2.0
}

/// Recent commands on one time axis, so that slow ones stand out.
#[component]
fn Comparison(
    recent: Memo<Vec<SentCommand>>,
    shown: Memo<Option<SentCommand>>,
    picked: RwSignal<Option<u32>>,
) -> impl IntoView {
    let end = Memo::new(move |_| recent.with(|r| axis_end(r)));
    let label = move |part: f64| {
        let seconds = (end.get() * part * 100.0).round() / 100.0;
        let text = if part == 0.0 { "Sent".into() } else { format!("{seconds} s") };
        view! { <i style=format!("left:{}%", part * 100.0)>{text}</i> }
    };
    let row = move |id: u32| {
        let sent = Memo::new(move |_| recent.with(|r| r.iter().find(|c| c.id == id).cloned()));
        let is_shown = move || shown.with(|s| s.as_ref().is_some_and(|s| s.id == id));
        view! {
            <button type="button" class="wf-row" class:on=is_shown on:click=move |_| picked.set(Some(id))>
                {move || sent.get().map(|sent| timing(&sent, end.get()))}
            </button>
        }
    };
    view! {
        <div class="wf">
            <div class="wf-head">
                <span>"Recent commands"</span>
                <div class="wf-axis num">{move || [0.0, 0.5, 1.0].map(label).into_iter().collect_view()}</div>
                <span></span>
            </div>
            <For
                each=move || recent.with(|r| r.iter().map(|c| c.id).collect::<Vec<_>>())
                key=|id| *id
                children=row
            />
        </div>
    }
}

fn timing(sent: &SentCommand, end: f64) -> impl IntoView + use<> {
    let mut from = 0.0;
    let mut bars = vec![];
    let whole = |class: &'static str| view! { <i class=class style="left:0;width:100%"></i> }.into_any();
    for (i, stage) in Stage::ALL.into_iter().enumerate() {
        let Some(report) = sent.stages.get(stage) else { continue };
        let to = report.t - sent.t;
        let class = if report.ok { format!("p{i}") } else { "bad".into() };
        let style = format!("left:{:.2}%;width:{:.2}%", from / end * 100.0, (to - from) / end * 100.0);
        let title = format!("{}: +{:.2} s", stage_label(stage), to - from);
        bars.push(view! { <i class=class title=title style=style></i> }.into_any());
        from = to;
    }
    let is_accepted = sent.is_accepted_only();
    let class = if is_accepted { "ok" } else { outcome_class(sent.outcome) };
    let result = match sent.outcome {
        Outcome::Done | Outcome::Failed => format!("{from:.1} s"),
        Outcome::Running => "…".into(),
        Outcome::TimedOut => {
            if sent.is_unheard() {
                bars.push(whole("none"));
                "No answer".into()
            } else {
                "Not confirmed".into()
            }
        }
        Outcome::Unconfirmed if is_accepted => "Accepted".into(),
        Outcome::Unconfirmed => {
            if from == 0.0 {
                bars.push(whole("hush"));
            }
            "Not confirmed".into()
        }
    };
    view! {
        <span class="wf-name"><b class="mono">{sent.count}</b><span class="mono">{sent.path()}</span></span>
        <span class="wf-bar">{bars}</span>
        <span class=format!("num {class}-text")>{result}</span>
    }
}

/// How many of the recent commands ended in which way.
#[component]
fn Totals(recent: Memo<Vec<SentCommand>>) -> impl IntoView {
    type Matches = fn(&SentCommand) -> bool;
    let count = move |is: Matches| recent.with(|r| r.iter().filter(|c| is(c)).count());
    let item = move |is: Matches, class: &'static str, label: &'static str| {
        view! { <span><i class=format!("sw {class}")></i>{move || count(is)}" "{label}</span> }
    };
    let if_any = move |is: Matches, class: &'static str, label: &'static str| {
        move || (count(is) > 0).then(|| item(is, class, label))
    };
    let completes = packets().capabilities().stages.contains(&Stage::Completed);
    let best = if completes {
        item(|c| c.outcome == Outcome::Done, "ok", "completed")
    } else {
        item(SentCommand::is_accepted_only, "ok", "accepted")
    };
    view! {
        <p class="legend">
            {best}
            {item(|c| c.outcome == Outcome::Failed, "alarm", "rejected")}
            {item(|c| c.outcome == Outcome::TimedOut, "warn", "no answer")}
            {if_any(|c| c.outcome == Outcome::Unconfirmed && !c.is_accepted_only(), "quiet", "not confirmed")}
            {if_any(|c| c.outcome == Outcome::Running, "run", "in progress")}
        </p>
    }
}
