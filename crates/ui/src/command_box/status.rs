use firstbeep_core::format;
use firstbeep_core::language::{Action, CommandRequest, Condition, Entry, ack_text};
use firstbeep_core::proto::{Ack, Integrity};
use firstbeep_core::wire;
use leptos::prelude::*;

use super::BoxState;
use crate::components::icon;
use crate::link::note_unsent;
use crate::state::{Ctx, Topic};

/// One line that says what will happen, or what is still missing.
#[component]
pub fn Status(state: BoxState) -> impl IntoView {
    let ctx = state.ctx;
    move || {
        if state.asks_to_hold.get() {
            return warning("Press and hold the send button to confirm.".into());
        }
        let view_only = ctx.view_only();
        if ctx.desk.draft.with(|text| text.trim().is_empty()) {
            return view_only.map_or_else(usual_hint, off);
        }
        match state.entry.get() {
            Ok(Entry::Note(_)) if view_only.is_some() && note_unsent().is_some() => {
                off(note_unsent().unwrap_or_default().into())
            }
            // The bytes of a raw packet can be looked at all the same.
            Ok(Entry::Command(_) | Entry::Queue(_) | Entry::Alert(_)) if view_only.is_some() => {
                off(view_only.unwrap_or_default())
            }
            Ok(Entry::Command(request)) => command(ctx, &request),
            Ok(Entry::Queue(_)) if ctx.runs.is_busy() => {
                warning("Something else is running. Stop it or wait for it to finish.".into())
            }
            Ok(Entry::Queue(steps)) => note(format!("{} steps. Stops at the first one that fails.", steps.len())),
            Ok(Entry::Note(_)) => {
                let place = state.subsystem.get().map_or("every chart", |subsystem| subsystem.name);
                note(format!("Adds this note at {} UTC, on {place}", format::clock(ctx.now.get())))
            }
            Ok(Entry::Alert(condition)) => alert(ctx, condition),
            Ok(Entry::Raw(raw)) if raw.integrity == Integrity::Wrong => warning(raw.summary()),
            Ok(Entry::Raw(raw)) => note(raw.summary()),
            Err(_) if state.suggestions.with(|list| list.iter().any(|s| !matches!(s.action, Action::Insert(_)))) => {
                note("Press Enter to open the marked result".into())
            }
            Err(mistake) => note(mistake),
        }
    }
}

/// Nothing can be sent, for this reason.
fn off(why: String) -> AnyView {
    view! { <span class="note view-only">{icon("lock")}{why}</span> }.into_any()
}

fn note(text: String) -> AnyView {
    view! { <span class="note">{text}</span> }.into_any()
}

fn warning(text: String) -> AnyView {
    view! { <span class="note warn-text">{text}</span> }.into_any()
}

fn usual_hint() -> AnyView {
    view! {
        <span class="note">
            "Send, search or check"
            <span class="desk">
                ". Press "<kbd>"/"</kbd>" to type, "<kbd>"↑"</kbd>" for earlier entries"
            </span>
        </span>
    }
    .into_any()
}

fn alert(ctx: Ctx, condition: Condition) -> AnyView {
    let value = ctx.read(Topic::Values, |ground| ground.history.latest(condition.param));
    note(format!("Alerts when {}. Now {}", condition.text(), condition.param.text(value)))
}

/// The exact bytes that will be sent.
fn command(ctx: Ctx, request: &CommandRequest) -> AnyView {
    // Only a time tag depends on the time.
    let now = if request.at.is_some() { ctx.now.get() } else { 0.0 };
    let count = ctx.read(Topic::Activity, |ground| ground.commands.next_count());
    let bytes = match wire::encode_for_link(request, count, now) {
        Ok(bytes) => bytes,
        Err(mistake) => return warning(mistake),
    };
    let release = request.at.and_then(|at| at.resolve(now).ok());
    let release = release.map(|t| release_text(t, now));
    let reports = match request.ack {
        Ack::ALL => None,
        Ack::NONE => Some("No success reports".to_string()),
        some => Some(format!("Reports: {}", ack_text(some))),
    };
    let extra: Vec<String> = [release, reports].into_iter().flatten().collect();
    let extra = (!extra.is_empty()).then(|| view! { <b class="plain-note">{extra.join(". ")}</b> });
    let title = "The exact bytes that will be sent";
    view! { <span class="note mono" title=title>{extra}{format::hex(&bytes)}</span> }.into_any()
}

/// When a time-tagged command runs, for people.
pub fn release_text(release: f64, now: f64) -> String {
    format!("Runs {} UTC, in {}", format::stamp(release).replace('T', " "), format::until(release - now))
}
