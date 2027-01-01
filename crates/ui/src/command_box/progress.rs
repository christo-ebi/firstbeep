use firstbeep_core::format;
use firstbeep_core::language::{Entry, Step};
use firstbeep_core::wire;
use leptos::prelude::*;

use super::BoxState;
use crate::components::{StartedBy, icon, outcome_class, stage_dots, step_mark, step_rows};
use crate::folder::in_folder;
use crate::state::{Topic, use_ctx};

/// Progress of the command that was sent last.
#[component]
pub fn LastCommand() -> impl IntoView {
    let ctx = use_ctx();
    let sent = Memo::new(move |_| {
        let id = ctx.desk.last_sent.get()?;
        ctx.read(Topic::Activity, |ground| ground.commands.get(id).cloned())
    });
    move || {
        sent.get().map(|sent| {
            view! {
                <div class=format!("last {}", outcome_class(sent.outcome)) role="status">
                    <span class="mono">{format!("TC {}", sent.count)}</span>
                    <span class="mono grow">{sent.text.clone()}</span>
                    {stage_dots(&sent)}
                    <span>{sent.summary()}</span>
                    <Dismiss on_dismiss=move || ctx.desk.last_sent.set(None)/>
                </div>
            }
        })
    }
}

/// The queue that is running, or how it ended.
#[component]
pub fn QueueProgress() -> impl IntoView {
    let ctx = use_ctx();
    move || {
        ctx.runs.queue.get().map(|run| {
            let result = match run.finished {
                Some(true) => "ok",
                Some(false) => "alarm",
                None => "",
            };
            let by = (!run.is_over()).then(|| view! { <StartedBy/> });
            let button = if run.is_over() {
                view! { <Dismiss on_dismiss=move || ctx.runs.queue.set(None)/> }.into_any()
            } else {
                view! {
                    <button type="button" class="btn stop" disabled=move || ctx.view_only().is_some() on:click=move |_| ctx.runs.stop()>
                        {icon("stop")}"Stop"
                    </button>
                }
                .into_any()
            };
            view! {
                <div class=format!("plan {result}") role="status">
                    <div class="row"><b>{run.verdict()}</b><span class="grow">{by}</span>{button}</div>
                    <ol>{step_rows(&run)}</ol>
                </div>
            }
        })
    }
}

#[component]
fn Dismiss(on_dismiss: impl Fn() + 'static) -> impl IntoView {
    view! {
        <button type="button" class="icon-btn small" aria-label="Dismiss" on:click=move |_| on_dismiss()>
            {icon("close")}
        </button>
    }
}

/// Everything that a queue or raw packet will do, before it is started.
#[component]
pub fn Review(state: BoxState) -> impl IntoView {
    move || match state.entry.get().ok()? {
        Entry::Queue(steps) if !state.ctx.runs.is_busy() => Some(queue_review(state, &steps)),
        Entry::Raw(raw) => Some(packet_review(&raw.bytes)),
        _ => None,
    }
}

fn queue_review(state: BoxState, steps: &[Step]) -> AnyView {
    let ctx = state.ctx;
    let save = move |_| {
        let text = ctx.desk.draft.get_untracked();
        let lines = text.split(';').map(|line| line.trim().to_string()).filter(|line| !line.is_empty());
        ctx.sheets.add("From the command box".into(), lines.collect(), vec![]);
        state.clear();
    };
    let row = |(i, step): (usize, &Step)| {
        view! { <li>{step_mark(i + 1, None, false)}<span class="grow">{step.text()}</span></li> }
    };
    view! {
        <div class="plan">
            <div class="row">
                <b>"Review"</b>
                <a href=in_folder("/runsheets") class="link" on:click=save>"Save as runsheet"</a>
            </div>
            <ol>{steps.iter().enumerate().map(row).collect_view()}</ol>
        </div>
    }
    .into_any()
}

fn packet_review(bytes: &[u8]) -> AnyView {
    let mut fields = wire::fields(bytes);
    if fields.is_empty() {
        return view! { <div class="plan raw"><span>{format::hex(bytes)}</span></div> }.into_any();
    }
    let field = |f: firstbeep_core::proto::Field| {
        view! { <span><small>{f.name}</small><b class="num">{f.value}</b></span> }
    };
    view! { <div class="plan raw">{fields.drain(..).map(field).collect_view()}</div> }.into_any()
}
