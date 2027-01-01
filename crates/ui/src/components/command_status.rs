use firstbeep_core::ground::{Kind, Outcome, SentCommand};
use firstbeep_core::mission::messages::address;
use firstbeep_core::mission::packets;
use firstbeep_core::proto::Stage;
use firstbeep_core::run::QueueRun;
use leptos::prelude::*;

use super::icon;
use crate::state::use_ctx;

/// Name of an outcome in the stylesheet.
pub fn outcome_class(outcome: Outcome) -> &'static str {
    match outcome {
        Outcome::Running => "run",
        Outcome::Done => "ok",
        Outcome::Failed => "alarm",
        Outcome::TimedOut => "warn",
        Outcome::Unconfirmed => "quiet",
    }
}

/// One dot for each stage of a command.
pub fn stage_dots(sent: &SentCommand) -> impl IntoView + use<> {
    let next = sent.next_stage();
    let label = format!("Verification: {}", sent.summary());
    let dot = |stage: Stage| match (sent.stages.get(stage), sent.outcome) {
        (Some(report), _) if report.ok => "dot ok",
        (Some(_), _) => "dot alarm",
        (None, Outcome::Running) if next == Some(stage) => "dot next",
        (None, Outcome::TimedOut) if next == Some(stage) => "dot warn",
        (None, _) if !sent.ack.asks(stage) => "dot off",
        _ => "dot",
    };
    let dots =
        packets().capabilities().stages.iter().copied().map(|stage| view! { <i class=dot(stage)></i> }).collect_view();
    view! { <span class="dots" role="img" aria-label=label>{dots}</span> }
}

/// Who answers, how the command got there, and who sent it, if that is known.
pub fn destination(sent: &SentCommand) -> String {
    let to = format!("{}, {}", sent.app.label(), address(sent.app));
    let how = match sent.kind {
        Kind::NotSent => "Not sent".into(),
        Kind::Schedule(_) => format!("Sent to the scheduler, {to}"),
        Kind::Released(_) => format!("Released on board to {to}"),
        Kind::Command | Kind::Raw => format!("Sent to {to}"),
    };
    match &sent.by {
        Some(by) => format!("{how} · {by}"),
        None => how,
    }
}

/// Who started what is running, if that is known.
#[component]
pub fn StartedBy() -> impl IntoView {
    let by = use_ctx().runs.by;
    move || {
        let by = by.get();
        (!by.is_empty()).then(|| view! { <small class="faint">"Started by "{by}</small> })
    }
}

/// Number of a step, or a sign of how it went.
pub fn step_mark(number: usize, ok: Option<bool>, is_active: bool) -> AnyView {
    match ok {
        Some(true) => view! { <i class="mark ok">{icon("ok")}</i> }.into_any(),
        Some(false) => view! { <i class="mark alarm">{icon("close")}</i> }.into_any(),
        None => view! { <i class="mark" class:active=is_active>{number}</i> }.into_any(),
    }
}

/// The steps of a queue with their results.
pub fn step_rows(run: &QueueRun) -> impl IntoView + use<> {
    let row = |(i, step): (usize, &firstbeep_core::language::Step)| {
        let result = run.results.get(i);
        let is_active = !run.is_over() && run.results.len() == i;
        let mark = step_mark(i + 1, result.map(|r| r.ok), is_active);
        let note = result.map(|r| r.note.clone());
        view! { <li>{mark}<span class="grow">{step.text()}</span><small class="num">{note}</small></li> }
    };
    run.steps.iter().enumerate().map(row).collect_view()
}
