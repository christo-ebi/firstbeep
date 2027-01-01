use std::collections::BTreeSet;

use firstbeep_core::language::{Line, read_line};
use firstbeep_core::limits::RUNSHEET_LINES;
use firstbeep_core::run::{Action, Mark, Phase, RunsheetRun};
use leptos::html::Input;
use leptos::prelude::*;

use super::controls::{Controls, EditorState, RunStatus};
use super::line_input::LineInput;
use super::line_mark;
use super::watch::{ValueTile, WatchPanel};
use crate::browser;
use crate::components::{Help, SendButton, ViewOnlyNote, icon};
use crate::state::storage::RECORD;
use crate::state::{Saved, use_ctx};

/// Something a line can be, as a button to start from.
struct LineKind {
    label: &'static str,
    /// Text to begin with.
    start: &'static str,
    help: &'static str,
    example: &'static str,
}

const LINE_KINDS: [LineKind; 6] = [
    LineKind {
        label: "Telemetry",
        start: "watch ",
        help: "Shows a live value in this line, and records it when the line runs.",
        example: "watch OBC.MODE",
    },
    LineKind { label: "Wait", start: "wait 10s", help: "Pauses before the next line.", example: "wait 10s" },
    LineKind {
        label: "Check",
        start: "expect ",
        help: "Passes when a value is reached in time. Otherwise the run stops.",
        example: "expect BUS_V > 27 in 10s",
    },
    LineKind {
        label: "Hold point",
        start: "hold ",
        help: "Stops until a person presses Continue.",
        example: "hold Check the harness",
    },
    LineKind {
        label: "Note",
        start: "note ",
        help: "Adds a time-stamped note to the charts and test record.",
        example: "note Vacuum reached",
    },
    LineKind {
        label: "Comment",
        start: "# ",
        help: "Explains something to the reader. Does nothing when run.",
        example: "# Heater part",
    },
];

/// Moving a line with the mouse.
#[derive(Clone, Copy)]
struct Drag {
    line: RwSignal<Option<usize>>,
    over: RwSignal<Option<usize>>,
}

impl Drag {
    fn end(self) {
        self.line.set(None);
        self.over.set(None);
    }
}

#[component]
pub fn Editor(id: u32) -> impl IntoView {
    let ctx = use_ctx();
    let sheet = Memo::new(move |_| ctx.sheets.get(id));
    let run = Memo::new(move |_| ctx.runs.sheet.get().filter(|run| run.sheet == ctx.sheets.key(id)));
    let state = EditorState {
        ctx,
        id,
        sheet,
        count: Memo::new(move |_| sheet.with(|s| s.as_ref().map_or(0, |s| s.lines.len()))),
        run,
        is_locked: Memo::new(move |_| {
            !ctx.sheets.can_change.get() || run.with(|r| r.as_ref().is_some_and(|r| !r.is_over()))
        }),
        is_busy: Memo::new(move |_| ctx.runs.is_busy()),
        picked: RwSignal::new(BTreeSet::new()),
    };
    // Positions mean something else after lines are added or removed.
    Effect::new(move |_| {
        state.count.track();
        state.picked.set(BTreeSet::new());
    });
    let drag = Drag { line: RwSignal::new(None), over: RwSignal::new(None) };
    let new_line = NodeRef::<Input>::new();
    view! {
        <section class="card flush sheet">
            <EditorHead state=state/>
            <div class="sheet-run">
                <div class="sheet-buttons"><Controls state=state/></div>
                <RunStatus state=state/>
                <ViewOnlyNote/>
            </div>
            <WatchPanel id=id/>
            <ol class="lines">
                <For
                    each=move || 0..state.count.get()
                    key=|line| *line
                    children=move |line| view! { <LineRow state=state line=line drag=drag new_line=new_line/> }
                />
            </ol>
            <Show when=move || !state.is_locked.get()><NewLine state=state input=new_line/></Show>
        </section>
    }
}

#[component]
fn EditorHead(state: EditorState) -> impl IntoView {
    let sheets = use_ctx().sheets;
    let EditorState { id, sheet, .. } = state;
    let name = move || sheet.with(|s| s.as_ref().map(|s| s.name.clone())).unwrap_or_default();
    let rename = move |e| {
        let name = event_target_value(&e).replace(['\n', RECORD], " ");
        sheets.edit(id, |sheet| sheet.name = name);
    };
    let duplicate = move |_| {
        if let Some(sheet) = sheet.get_untracked() {
            sheets.add(format!("{} copy", sheet.name), sheet.lines, sheet.watch);
        }
    };
    let file = move || sheet.with(|s| s.as_ref().map(|s| browser::text_file(&s.to_text())));
    view! {
        <header class="sheet-head">
            <input
                type="text"
                class="sheet-name"
                aria-label="Runsheet name"
                maxlength="80"
                disabled=state.is_locked
                prop:value=name
                on:input=rename
            />
            <button type="button" class="link" disabled=move || !sheets.can_change.get() on:click=duplicate>
                "Duplicate"
            </button>
            <a class="link" download=move || format!("{}.txt", name()) href=file>"Export"</a>
            <button
                type="button"
                class="link alarm-text"
                disabled=state.is_locked
                on:click=move |_| sheets.delete(id)
            >
                "Delete"
            </button>
            <SavedAs id=id/>
        </header>
    }
}

/// Says where the runsheet is kept, and whether it is.
#[component]
fn SavedAs(id: u32) -> impl IntoView {
    let files = use_ctx().sheets.files;
    let place = move || files.name(id).map_or_else(|| "a new file".to_string(), |name| format!("runsheets/{name}"));
    move || match files.saved.get() {
        Saved::Yes => {
            view! { <small class="saved muted">"Saved in "<span class="mono">{place}</span></small> }.into_any()
        }
        Saved::NotYet => view! { <small class="saved muted">"Saving"</small> }.into_any(),
        Saved::No(why) => view! { <small class="saved alarm-text">"Not saved. "{why}</small> }.into_any(),
    }
}

#[component]
fn LineRow(state: EditorState, line: usize, drag: Drag, new_line: NodeRef<Input>) -> impl IntoView {
    let sheets = use_ctx().sheets;
    let text = Memo::new(move |_| {
        state.sheet.with(|s| s.as_ref().and_then(|s| s.lines.get(line).cloned())).unwrap_or_default()
    });
    let meaning = Memo::new(move |_| read_line(&text.get()));
    let is_comment = Memo::new(move |_| meaning.with(|m| *m == Ok(Line::Comment)));
    let is_here = Memo::new(move |_| {
        let is_at = |run: &RunsheetRun| run.at == line && !run.is_over();
        state.run.with(|run| run.as_ref().is_some_and(is_at))
    });
    let is_active = Memo::new(move |_| is_here.get() && state.phase() == Some(Phase::Running));
    let result = Memo::new(move |_| state.run.with(|run| run.as_ref().and_then(|r| r.result(line).cloned())));
    let is_target = move || drag.over.get() == Some(line) && drag.line.get().is_some_and(|from| from != line);
    let drag_over = move |e: leptos::ev::DragEvent| {
        if drag.line.get_untracked().is_some() {
            e.prevent_default();
            if drag.over.get_untracked() != Some(line) {
                drag.over.set(Some(line));
            }
        }
    };
    let drop_here = move |e: leptos::ev::DragEvent| {
        e.prevent_default();
        if let Some(from) = drag.line.get_untracked() {
            move_line(state, from, line);
        }
        drag.end();
    };
    let write = Callback::new(move |new: String| {
        sheets.edit(state.id, |sheet| {
            if let Some(text) = sheet.lines.get_mut(line) {
                *text = new;
            }
        });
    });
    let go_to_new_line = Callback::new(move |()| {
        if let Some(input) = new_line.get_untracked() {
            let _ = input.focus();
        }
    });
    let is_picked = move || state.picked.with(|p| p.contains(&line));
    let pick = move |_| {
        state.picked.update(|picked| {
            if !picked.remove(&line) {
                picked.insert(line);
            }
        });
    };
    let watched = move || match meaning.get() {
        Ok(Line::Watch(params)) => {
            let tile = |param| view! { <ValueTile param=param/> };
            Some(view! { <div class="watch-line">{params.into_iter().map(tile).collect_view()}</div> })
        }
        _ => None,
    };
    view! {
        <li class:here=is_here class:comment=is_comment class:drop=is_target on:dragover=drag_over on:drop=drop_here>
            <span
                class="grip"
                draggable=move || (!state.is_locked.get()).to_string()
                title="Drag to move"
                aria-hidden="true"
                on:dragstart=move |_| drag.line.set(Some(line))
                on:dragend=move |_| drag.end()
            >
                {icon("grip")}
            </span>
            <button
                type="button"
                class="pick-line"
                role="checkbox"
                aria-checked=move || is_picked().to_string()
                aria-label=format!("Select line {}", line + 1)
                title="Select to run on its own"
                disabled=move || state.is_locked.get() || is_comment.get()
                on:click=pick
            >
                <i class="box" class:on=is_picked>{icon("ok")}</i>
            </button>
            {move || line_mark(result.get().as_ref(), line, is_active.get())}
            <div class="grow">
                <LineInput
                    value=text
                    disabled=state.is_locked
                    label=format!("Line {}", line + 1)
                    on_input=write
                    on_enter=go_to_new_line
                />
                {watched}
                {move || line_note(result.get().map(|r| (r.mark, r.note)), meaning.get())}
            </div>
            <LineTools state=state line=line meaning=meaning/>
        </li>
    }
}

/// How a line went, what is wrong with it, or what it is.
fn line_note(result: Option<(Mark, String)>, meaning: Result<Line, String>) -> AnyView {
    match (result, meaning) {
        (Some((Mark::Failed, note)), _) => view! { <small class="alarm-text">{note}</small> }.into_any(),
        (Some((_, note)), _) => view! { <small>{note}</small> }.into_any(),
        (None, Err(mistake)) => view! { <small class="warn-text">{mistake}</small> }.into_any(),
        (None, Ok(line)) => {
            let tag = line.is_critical().then(|| view! { " "<span class="tag">"Critical"</span> });
            view! { <small>{line.kind()}{tag}</small> }.into_any()
        }
    }
}

fn move_line(state: EditorState, from: usize, to: usize) {
    state.ctx.sheets.edit(state.id, |sheet| {
        if from < sheet.lines.len() && to < sheet.lines.len() {
            let line = sheet.lines.remove(from);
            sheet.lines.insert(to, line);
        }
    });
    state.picked.set(BTreeSet::new());
}

/// Buttons at the end of a line.
#[component]
fn LineTools(state: EditorState, line: usize, meaning: Memo<Result<Line, String>>) -> impl IntoView {
    let ctx = use_ctx();
    let is_locked = state.is_locked;
    let is_comment = move || meaning.with(|m| *m == Ok(Line::Comment));
    let is_critical = Signal::derive(move || meaning.with(|m| m.as_ref().is_ok_and(Line::is_critical)));
    let cannot_run = Signal::derive(move || state.is_busy.get() || meaning.with(Result::is_err));
    let run_only = Callback::new(move |()| state.start(&[line], false));
    let start_here = move |_| {
        let rest: Vec<usize> = (line..state.count.get_untracked()).collect();
        state.start(&rest, true);
        ctx.runs.act(Action::Pause);
    };
    let is_last = move || line + 1 >= state.count.get();
    let has_problems = move || state.sheet.with(|s| s.as_ref().is_none_or(|s| s.problems() > 0));
    let number = line + 1;
    view! {
        <span class="line-tools">
            <Show when=move || !is_locked.get() && !is_comment()>
                <SendButton
                    round=true
                    quiet=true
                    label="Run only this line"
                    symbol="play"
                    is_critical=is_critical
                    disabled=cannot_run
                    on_send=run_only
                />
            </Show>
            <button
                type="button"
                class="icon-btn small"
                aria-label=format!("Move line {number} up")
                title="Move up"
                disabled=move || is_locked.get() || line == 0
                on:click=move |_| move_line(state, line, line.saturating_sub(1))
            >
                {icon("chev-up")}
            </button>
            <button
                type="button"
                class="icon-btn small"
                aria-label=format!("Move line {number} down")
                title="Move down"
                disabled=move || is_locked.get() || is_last()
                on:click=move |_| move_line(state, line, line + 1)
            >
                {icon("down")}
            </button>
            <button
                type="button"
                class="icon-btn small"
                aria-label=format!("Pause ready at line {number}")
                title="Start from here (pauses first)"
                disabled=move || state.is_busy.get() || is_comment() || has_problems() || ctx.view_only().is_some()
                on:click=start_here
            >
                {icon("from-here")}
            </button>
            <button
                type="button"
                class="icon-btn small"
                aria-label=format!("Delete line {number}")
                title="Delete"
                disabled=is_locked
                on:click=move |_| ctx.sheets.delete_line(state.id, line)
            >
                {icon("close")}
            </button>
        </span>
    }
}

/// The field for another line, with buttons for its kinds.
#[component]
fn NewLine(state: EditorState, input: NodeRef<Input>) -> impl IntoView {
    let sheets = use_ctx().sheets;
    let text = RwSignal::new(String::new());
    let add = move || {
        let line = text.get_untracked().trim().to_string();
        if !line.is_empty() && state.count.get_untracked() < RUNSHEET_LINES {
            sheets.edit(state.id, |sheet| sheet.lines.push(line));
            text.set(String::new());
        }
    };
    let begin = move |start: &'static str| {
        text.set(start.into());
        if let Some(input) = input.get_untracked() {
            let _ = input.focus();
        }
    };
    let kind_button = move |kind: LineKind| {
        view! {
            <button
                type="button"
                class="tipped"
                data-tip=format!("{}\nExample: {}", kind.help, kind.example)
                aria-description=format!("{} Example: {}", kind.help, kind.example)
                on:click=move |_| begin(kind.start)
            >
                {kind.label}
            </button>
        }
    };
    let mistake = move || {
        let text = text.get();
        let mistake = if text.trim().is_empty() { None } else { read_line(&text).err() };
        mistake.map(|what| view! { <small class="faint">{what}</small> })
    };
    view! {
        <div class="sheet-add">
            <div class="row">
                <LineInput
                    node=input
                    value=text
                    disabled=false
                    label="New line".into()
                    placeholder="Add a command, check, wait or hold"
                    on_input=Callback::new(move |new| text.set(new))
                    on_enter=Callback::new(move |()| add())
                />
                <button
                    type="button"
                    class="btn"
                    disabled=move || text.with(|t| t.trim().is_empty())
                    on:pointerdown=move |e| e.prevent_default()
                    on:click=move |_| add()
                >
                    "Add"
                </button>
            </div>
            <div class="pills">{LINE_KINDS.map(kind_button).into_iter().collect_view()}<LineHelp/></div>
            {mistake}
        </div>
    }
}

#[component]
fn LineHelp() -> impl IntoView {
    let row = |kind: LineKind| {
        view! { <div><dt>{kind.label}</dt><dd>{kind.help}" "<code>{kind.example}</code></dd></div> }
    };
    view! {
        <Help id="help-lines" title="What a line can do">
            <dl class="help-list kinds">
                <div>
                    <dt>"Command"</dt>
                    <dd>"Sends a TC and waits until it completes. "<code>"OBC.SET_MODE mode=SAFE"</code></dd>
                </div>
                {LINE_KINDS.map(row).into_iter().collect_view()}
            </dl>
            <p>"Lines run from top to bottom. The run stops at the first line that fails and asks you what to do."</p>
        </Help>
    }
}
