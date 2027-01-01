//! Runsheets: lists of commands, checks and waits that can be saved and run
//! again.
//!
//! - this file: the list of runsheets, import, and the record of past runs
//! - `editor`: the open runsheet with its lines
//! - `controls`: starting, pausing and stopping it
//! - `line_input`: the field for one line, with suggestions
//! - `watch`: live telemetry and events beside the lines

mod controls;
mod editor;
mod line_input;
mod watch;

use firstbeep_core::format;
use firstbeep_core::language::Runsheet;
use firstbeep_core::run::{LineResult, Mark, RunsheetRun};
use leptos::prelude::*;

use crate::browser;
use crate::components::{PageHead, icon, report_link};
use crate::state::{Sheets, use_ctx};
use editor::Editor;

/// Largest file that can be a runsheet, in bytes.
const MAX_FILE: f64 = 262_144.0;

#[component]
pub fn RunsheetsPage() -> impl IntoView {
    let ctx = use_ctx();
    let sheets = ctx.sheets;
    let open = Memo::new(move |_| sheets.open());
    let mistake = RwSignal::new(None::<String>);
    let ids = move || sheets.all.with(|all| all.iter().map(|s| s.id).collect::<Vec<_>>());
    view! {
        <div class="page">
            <PageHead
                title="Runsheets"
                text="Lists of commands, checks and waits that you can save and run again."
            />
            <div class="split sheets">
                <div class="main-col">
                    <Show when=move || sheets.can_change.get()>
                    <div class="filters">
                        <button
                            type="button"
                            class="btn solid"
                            on:click=move |_| sheets.add("New runsheet".into(), vec![], vec![])
                        >
                            {icon("plus")}"New"
                        </button>
                        <label class="btn file">
                            "Import"
                            <input
                                type="file"
                                accept=".txt,text/plain"
                                on:change=move |e| import(sheets, event_target(&e), mistake)
                            />
                        </label>
                        <Show when=move || sheets.can_undo()>
                            <button type="button" class="link" on:click=move |_| sheets.undo()>"Undo"</button>
                        </Show>
                    </div>
                    </Show>
                    {move || {
                        mistake.get().map(|text| view! { <p class="banner" role="alert">{icon("warn")}{text}</p> })
                    }}
                    <For each=ids key=|id| *id children=move |id| view! { <SheetButton id=id open=open/> }/>
                    <Show when=move || open.get().is_none()>
                        <p class="muted">"No runsheets yet."</p>
                    </Show>
                </div>
                {move || open.get().map(|id| view! { <Editor id=id/> })}
            </div>
            <PastRuns/>
        </div>
    }
}

/// Reads a file that the user picked.
fn import(sheets: Sheets, input: web_sys::HtmlInputElement, mistake: RwSignal<Option<String>>) {
    let Some(file) = input.files().and_then(|files| files.get(0)) else { return };
    // So that the same file can be picked again.
    input.set_value("");
    if file.size() > MAX_FILE {
        mistake.set(Some("That file is too large to be a runsheet.".into()));
        return;
    }
    let name = file.name();
    leptos::task::spawn_local(async move {
        let text = wasm_bindgen_futures::JsFuture::from(file.text()).await.ok().and_then(|t| t.as_string());
        let sheet = text
            .ok_or("That file could not be read.".to_string())
            .and_then(|text| Runsheet::from_text(&text, 0, name.trim_end_matches(".txt")));
        match sheet {
            Ok(sheet) => {
                mistake.set(None);
                sheets.add(sheet.name, sheet.lines, sheet.watch);
            }
            Err(what) => mistake.set(Some(what)),
        }
    });
}

#[component]
fn SheetButton(id: u32, open: Memo<Option<u32>>) -> impl IntoView {
    let ctx = use_ctx();
    let sheet = Memo::new(move |_| ctx.sheets.get(id));
    // Whether it runs, and if so, whether it waits for someone.
    let waiting = Memo::new(move |_| {
        let is_mine = |run: &&RunsheetRun| run.sheet == ctx.sheets.key(id) && !run.is_over();
        ctx.runs.sheet.with(|run| run.as_ref().filter(is_mine).map(RunsheetRun::is_waiting))
    });
    let chip = move |problems: usize| match (waiting.get(), problems) {
        (Some(true), _) => Some(view! { <span class="chip warn">"Waiting for you"</span> }.into_any()),
        (Some(false), _) => Some(view! { <span class="chip run">"Running"</span> }.into_any()),
        (None, 0) => None,
        (None, n) => Some(view! { <span class="chip warn">{icon("warn")}{format!("{n} to fix")}</span> }.into_any()),
    };
    let content = move || {
        sheet.get().map(|sheet| {
            let count = sheet.lines.len();
            let lines = format!("{count} line{}", if count == 1 { "" } else { "s" });
            let chip = chip(sheet.problems());
            view! { <span class="row"><b class="wrap">{sheet.name}</b>{chip}</span><small>{lines}</small> }
        })
    };
    view! {
        <button
            type="button"
            class="card proc"
            class:on=move || open.get() == Some(id)
            on:click=move |_| ctx.sheets.select(id)
        >
            {content}
        </button>
    }
}

/// Number of a line, or a sign of how it went.
fn line_mark(result: Option<&LineResult>, line: usize, is_active: bool) -> AnyView {
    match result.map(|r| r.mark).filter(|_| !is_active) {
        Some(Mark::Ok) => view! { <i class="mark ok">{icon("ok")}</i> }.into_any(),
        Some(Mark::Failed) => view! { <i class="mark alarm">{icon("close")}</i> }.into_any(),
        Some(Mark::Skipped) => view! { <i class="mark skipped">{icon("minus")}</i> }.into_any(),
        None => view! { <i class="mark" class:active=is_active>{line + 1}</i> }.into_any(),
    }
}

/// Record of the runs in this session.
#[component]
fn PastRuns() -> impl IntoView {
    let past = use_ctx().runs.past_sheets;
    let row = |run: RunsheetRun| {
        let (class, symbol) = if run.is_clean() { ("chip ok", "ok") } else { ("chip alarm", "alarm") };
        let line = |(i, text): (usize, &str)| {
            let result = run.result(i);
            view! {
                <li>
                    {line_mark(result, i, false)}
                    <span class="grow mono wrap">{text.to_string()}</span>
                    <small>{result.map(|r| r.note.clone())}</small>
                </li>
            }
        };
        view! {
            <details class="quick">
                <summary>
                    <time class="num muted">{format::clock(run.started)}</time>
                    <span class="grow wrap">{run.name.clone()}</span>
                    <span class=class>{icon(symbol)}{run.status()}</span>
                </summary>
                <ol>{run.texts().enumerate().map(line).collect_view()}</ol>
                <p class="save">
                    <a
                        class="link"
                        download=format!("{}-report.txt", run.name)
                        href=browser::text_file(&run.report())
                    >
                        "Save as text"
                    </a>
                    {report_link(run.started)}
                </p>
            </details>
        }
    };
    view! {
        <Show when=move || past.with(|p| !p.is_empty())>
            <h2>"Runs this session"</h2>
            <div class="card flush">{move || past.get().into_iter().map(row).collect_view()}</div>
        </Show>
    }
}
