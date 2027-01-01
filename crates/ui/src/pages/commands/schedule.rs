use firstbeep_core::format;
use firstbeep_core::ground::{Activity, Slot};
use firstbeep_core::language::CommandRequest;
use firstbeep_core::mission::messages::{SCHEDULE_NAME, address};
use firstbeep_core::mission::{Command, ScheduleOperation, Scope};
use leptos::prelude::*;

use crate::components::{Help, TimeLink, icon};
use crate::state::{Topic, use_ctx};

/// Finished entries that stay on the list.
const FINISHED_SHOWN: usize = 5;

fn is_open(activity: &Activity) -> bool {
    matches!(activity.slot, Slot::Waiting | Slot::Sending)
}

/// The on-board schedule: time-tagged commands that wait to run.
#[component]
pub fn ScheduleCard(scope: Signal<Scope>) -> impl IntoView {
    let ctx = use_ctx();
    let is_on = ctx.memo(Topic::Activity, |ground| ground.schedule.is_on);
    // Waiting ones first, soonest on top, then the latest that are finished.
    let rows = ctx.memo(Topic::Activity, move |ground| {
        let scope = scope.get();
        let ours = || ground.schedule.iter().filter(|a| scope.includes(a.app()));
        let mut rows: Vec<Activity> = ours().filter(|a| is_open(a)).cloned().collect();
        rows.sort_by(|a, b| a.release.total_cmp(&b.release));
        rows.extend(ours().rev().filter(|a| !is_open(a)).take(FINISHED_SHOWN).cloned());
        rows
    });
    let send = move |operation: ScheduleOperation| {
        if let Some(command) = Command::scheduling(operation) {
            ctx.send(CommandRequest::new(command, vec![]));
        }
    };
    let toggle = move |_| {
        send(if is_on.get_untracked() { ScheduleOperation::Disable } else { ScheduleOperation::Enable });
    };
    let state = move || {
        if is_on.get() {
            view! { <span class="chip ok">{icon("ok")}"On"</span> }
        } else {
            view! { <span class="chip warn">{icon("pause")}"Off"</span> }
        }
    };
    let warning = move || {
        let waiting = rows.with(|r| r.iter().filter(|a| a.slot == Slot::Waiting).count());
        (!is_on.get() && waiting > 0).then(|| {
            let text = format!("The schedule is off. {waiting} waiting will not run unless it is switched on in time.");
            view! { <p class="banner">{icon("warn")}{text}</p> }
        })
    };
    let nothing = || {
        view! {
            <p class="empty">
                "Nothing scheduled. Choose “At a time” when you send a command, or add at=+10m in the command box."
            </p>
        }
    };
    view! {
        <section class="card flush schedule">
            <header class="card-head">
                <h2>"On-board schedule "<ScheduleHelp/></h2>
                <span class="tag plain mono">{SCHEDULE_NAME}</span>
                {state}
                <span class="grow"></span>
                <button type="button" class="btn" disabled=move || ctx.view_only().is_some() on:click=move |_| send(ScheduleOperation::Report)>
                    "Ask on board"
                </button>
                <button type="button" class="btn" disabled=move || ctx.view_only().is_some() on:click=toggle>
                    {move || if is_on.get() { "Switch off" } else { "Switch on" }}
                </button>
            </header>
            <Show when=move || rows.with(|r| !r.is_empty()) fallback=nothing>
                <table class="grid">
                    <thead>
                        <tr>
                            <th>"Runs at (UTC)"</th>
                            <th>"Command"</th>
                            <th class="hide-s">"App"</th>
                            <th>"State"</th>
                            <th></th>
                        </tr>
                    </thead>
                    <tbody>
                        <For
                            each=move || rows.get()
                            key=|a| (a.id, format!("{:?}", a.slot))
                            children=|activity| view! { <Row activity=activity/> }
                        />
                    </tbody>
                </table>
            </Show>
            {warning}
        </section>
    }
}

#[component]
fn ScheduleHelp() -> impl IntoView {
    view! {
        <Help id="help-schedule" title="Time-tagged commands">
            <p>
                "A time-tagged command is sent now and runs later. It travels inside another command to the \
                scheduler, which keeps it and releases it at its time, even with no ground contact."
            </p>
            <p>
                "This list is what the ground expects, worked out from the commands sent and the reports received. \
                “Ask on board” requests the scheduler's own list."
            </p>
            <p>"Commands that come due while the schedule or the computer is off are not run afterwards."</p>
        </Help>
    }
}

#[component]
fn Row(activity: Activity) -> impl IntoView {
    let ctx = use_ctx();
    let (app, release, count) = (activity.app(), activity.release, activity.count);
    let is_open = is_open(&activity);
    let time = if is_open {
        let left = move || format!("in {}", format::until(release - ctx.now.get()));
        view! { <b>{left}</b><small>{format::stamp(release).replace('T', " ")}</small> }.into_any()
    } else {
        view! { <TimeLink t=release param=activity.request.command.shows/> }.into_any()
    };
    let (class, symbol, text, reason) = match activity.slot {
        Slot::Sending => ("chip run", "clock", "Being sent", None),
        Slot::Waiting => ("chip", "clock", "Waiting", None),
        Slot::Released => ("chip ok", "ok", "Released", None),
        Slot::Deleted => ("chip", "close", "Deleted", None),
        Slot::Lost(why) => ("chip alarm", "alarm", "Did not run", Some(why)),
    };
    let delete = move |_| {
        let named = vec![app.apid.to_string(), count.to_string()];
        if let Some(delete) = Command::scheduling(ScheduleOperation::Delete) {
            ctx.send(CommandRequest::new(delete, named));
        }
    };
    let delete = (activity.slot == Slot::Waiting)
        .then(|| view! { <button type="button" class="link" disabled=move || ctx.view_only().is_some() on:click=delete>"Delete"</button> });
    view! {
        <tr class:done=!is_open>
            <td class="num">{time}</td>
            <td class="mono wrap">
                {activity.request.text()}
                <small class="mono">{format!("Request to {}, count {count}", address(app))}</small>
            </td>
            <td class="hide-s">{app.name}<small class="mono">{app.label()}</small></td>
            <td><span class=class>{icon(symbol)}{text}</span>{reason.map(|why| view! { <small>{why}</small> })}</td>
            <td class="r">{delete}</td>
        </tr>
    }
}
