use firstbeep_core::mission::{Command, Subsystem, capabilities};
use leptos::html::Div;
use leptos::prelude::*;

use super::BoxState;
use crate::components::{icon, place_popover};

/// Something the command box can do, as an example to start from.
#[derive(Clone, Copy, PartialEq)]
enum Idea {
    Check,
    Queue,
    Schedule,
    Note,
    Alert,
    Raw,
}

impl Idea {
    const ALL: [Idea; 6] = [Idea::Check, Idea::Queue, Idea::Schedule, Idea::Note, Idea::Alert, Idea::Raw];

    /// Icon, title and explanation.
    fn describe(self) -> (&'static str, &'static str, &'static str) {
        match self {
            Idea::Check => ("tests", "Send and check", "Send a command, then test a value"),
            Idea::Queue => ("queue", "Queue commands", "Several steps with waits, reviewed first"),
            Idea::Schedule => ("clock", "Run at a time", "Time-tagged, kept in the on-board schedule"),
            Idea::Note => ("note", "Add a note", "Marks the charts and test record"),
            Idea::Alert => ("events", "Set an alert", "Tells you when a value crosses a line"),
            Idea::Raw => ("packets", "Raw packet", "Decode or send hex bytes"),
        }
    }

    /// Not possible where one can only look.
    fn commands(self) -> bool {
        !matches!(self, Idea::Note | Idea::Raw)
    }

    fn text(self, subsystem: Option<Subsystem>) -> String {
        let command = example_command(subsystem);
        match self {
            Idea::Check => format!("{command} expect "),
            Idea::Queue => format!("{command}; wait 10s; "),
            Idea::Schedule => format!("{command} at="),
            Idea::Note => "note ".into(),
            Idea::Alert => "alert ".into(),
            Idea::Raw => "raw ".into(),
        }
    }
}

/// A harmless command, from this subsystem if it has one.
fn example_command(subsystem: Option<Subsystem>) -> String {
    let harmless = || Command::offered().filter(|c| !c.critical);
    let own = harmless().find(|c| subsystem.is_none_or(|u| u == c.app.subsystem));
    let Some(command) = own.or_else(|| harmless().next()) else { return String::new() };
    let args = command.args.iter().map(|arg| format!(" {}={}", arg.name, arg.default));
    std::iter::once(command.path()).chain(args).collect()
}

/// The plus button: what else can be done here.
#[component]
pub fn IdeasMenu(state: BoxState) -> impl IntoView {
    let popover = NodeRef::<Div>::new();
    let can_schedule = capabilities().schedule;
    let row = move |idea: Idea| {
        let (symbol, title, detail) = idea.describe();
        let choose = move |_| {
            let text = idea.text(state.subsystem.get_untracked());
            // The menu gives the focus back when it closes, so wait for that.
            request_animation_frame(move || {
                state.write(text);
                state.is_open.set(true);
            });
        };
        view! {
            <button
                type="button"
                class="menu-row"
                popovertarget="cmd-modes"
                popovertargetaction="hide"
                disabled=move || idea.commands() && state.ctx.view_only().is_some()
                on:click=choose
            >
                {icon(symbol)}<span><b>{title}</b><small>{detail}</small></span>
            </button>
        }
    };
    view! {
        <button
            type="button"
            class="icon-btn round"
            aria-label="More things to do"
            title="More things to do"
            popovertarget="cmd-modes"
            on:click=move |e| place_popover(&e, &popover)
        >
            {icon("plus")}
        </button>
        <div node_ref=popover id="cmd-modes" popover="auto" class="pop menu">
            {Idea::ALL.into_iter().filter(|i| *i != Idea::Schedule || can_schedule).map(row).collect_view()}
        </div>
    }
}
