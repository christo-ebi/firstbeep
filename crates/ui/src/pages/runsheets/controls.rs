use std::collections::BTreeSet;

use firstbeep_core::language::{Line, Runsheet, read_line};
use firstbeep_core::run::{Action, Phase, RunsheetRun};
use leptos::prelude::*;

use crate::components::{SendButton, StartedBy, icon};
use crate::state::{Ctx, use_ctx};

/// The parts of the editor that starting and stopping depends on.
#[derive(Clone, Copy)]
pub struct EditorState {
    pub ctx: Ctx,
    pub id: u32,
    pub sheet: Memo<Option<Runsheet>>,
    /// Number of lines.
    pub count: Memo<usize>,
    /// The present or last run of this runsheet.
    pub run: Memo<Option<RunsheetRun>>,
    /// It is being run, so it must not change.
    pub is_locked: Memo<bool>,
    /// This or something else is running.
    pub is_busy: Memo<bool>,
    /// Lines ticked to run on their own.
    pub picked: RwSignal<BTreeSet<usize>>,
}

impl EditorState {
    pub fn phase(self) -> Option<Phase> {
        self.run.with(|run| run.as_ref().map(|run| run.phase))
    }

    pub fn start(self, lines: &[usize], is_single: bool) {
        if let Some(sheet) = self.sheet.get_untracked() {
            self.ctx.runs.start_sheet(self.ctx.sheets.key(self.id), &sheet, lines, is_single);
        }
    }

    /// Whether running these lines, or only the first of them, would send a
    /// critical command.
    fn is_critical(self, lines: &[usize], is_single: bool) -> bool {
        let count = if is_single { 1 } else { usize::MAX };
        self.sheet.with(|sheet| {
            let all = sheet.iter().flat_map(|s| s.lines.iter().enumerate());
            let chosen = all.filter(|(i, _)| lines.contains(i)).filter_map(|(_, line)| read_line(line).ok());
            chosen.filter(|line| *line != Line::Comment).take(count).any(|line| line.is_critical())
        })
    }
}

/// The buttons that fit what the runsheet is doing.
#[component]
pub fn Controls(state: EditorState) -> impl IntoView {
    let shown = Memo::new(move |_| {
        let has_picked = state.picked.with(|p| !p.is_empty());
        (state.phase(), has_picked)
    });
    move || match shown.get() {
        (Some(Phase::Running), _) => view! { <RunningButtons/> }.into_any(),
        (Some(Phase::Failed), _) => view! { <WaitingButtons state=state has_failed=true/> }.into_any(),
        (Some(Phase::Paused | Phase::AtHold), _) => view! { <WaitingButtons state=state has_failed=false/> }.into_any(),
        (_, true) => view! { <PickedButtons state=state/> }.into_any(),
        _ => view! { <StartButtons state=state/> }.into_any(),
    }
}

#[component]
fn StopButton() -> impl IntoView {
    let ctx = use_ctx();
    let runs = ctx.runs;
    let stop = move |_| runs.stop();
    view! { <button type="button" class="btn stop" disabled=move || ctx.view_only().is_some() on:click=stop>{icon("stop")}"Stop"</button> }
}

#[component]
fn RunningButtons() -> impl IntoView {
    let ctx = use_ctx();
    let runs = ctx.runs;
    view! {
        <button type="button" class="btn" disabled=move || ctx.view_only().is_some() on:click=move |_| runs.act(Action::Pause)>
            {icon("pause")}"Pause after this line"
        </button>
        <StopButton/>
    }
}

#[component]
fn WaitingButtons(state: EditorState, has_failed: bool) -> impl IntoView {
    let ctx = use_ctx();
    let runs = ctx.runs;
    let go_on = move |is_single: bool| Callback::new(move |()| runs.act(Action::GoOn { is_single }));
    let is_critical = move |is_single: bool| {
        Signal::derive(move || state.run.with(|r| r.as_ref().is_some_and(|r| r.is_critical_ahead(is_single))))
    };
    let (all, one) = if has_failed { ("Retry and go on", "Retry this line") } else { ("Continue", "Run next line") };
    view! {
        <SendButton label=all symbol="play" is_critical=is_critical(false) disabled=false on_send=go_on(false)/>
        <SendButton
            label=one
            symbol="forward"
            quiet=true
            is_critical=is_critical(true)
            disabled=false
            on_send=go_on(true)
        />
        <button type="button" class="btn" disabled=move || ctx.view_only().is_some() on:click=move |_| runs.act(Action::Skip)>
            "Skip line"
        </button>
        <StopButton/>
    }
}

#[component]
fn StartButtons(state: EditorState) -> impl IntoView {
    let all = move || (0..state.count.get()).collect::<Vec<_>>();
    let is_blocked = Signal::derive(move || {
        let is_ready = state.sheet.with(|s| s.as_ref().is_some_and(|s| !s.lines.is_empty() && s.problems() == 0));
        state.is_busy.get() || !is_ready
    });
    let is_critical = move |is_single: bool| Signal::derive(move || state.is_critical(&all(), is_single));
    let start = move |is_single: bool| Callback::new(move |()| state.start(&untrack(all), is_single));
    view! {
        <SendButton
            label="Run all"
            symbol="play"
            is_critical=is_critical(false)
            disabled=is_blocked
            on_send=start(false)
        />
        <SendButton
            label="Run step by step"
            symbol="forward"
            quiet=true
            is_critical=is_critical(true)
            disabled=is_blocked
            on_send=start(true)
        />
    }
}

/// For lines that were ticked.
#[component]
fn PickedButtons(state: EditorState) -> impl IntoView {
    let picked = move || state.picked.with(|p| p.iter().copied().collect::<Vec<_>>());
    let is_blocked = Signal::derive(move || {
        let has_mistake = state.sheet.with(|sheet| {
            let line = |i: &usize| sheet.as_ref().and_then(|s| s.lines.get(*i));
            picked().iter().any(|i| line(i).is_none_or(|text| read_line(text).is_err()))
        });
        state.is_busy.get() || has_mistake
    });
    let is_critical = Signal::derive(move || state.is_critical(&picked(), false));
    let start = Callback::new(move |()| state.start(&untrack(picked), false));
    let button = move || {
        let label = if picked().len() == 1 { "Run selected line" } else { "Run selected lines" };
        view! { <SendButton label=label symbol="play" is_critical=is_critical disabled=is_blocked on_send=start/> }
    };
    view! {
        {button}
        <button type="button" class="btn" on:click=move |_| state.picked.set(BTreeSet::new())>
            "Clear selection"
        </button>
    }
}

/// How the run is going, or why it cannot start.
#[component]
pub fn RunStatus(state: EditorState) -> impl IntoView {
    move || {
        if let Some(run) = state.run.get() {
            return Some(run_status(&run));
        }
        if state.is_busy.get() {
            let text = "Something else is running. Wait for it to finish, or stop it from the top bar.";
            return Some(view! { <p class="muted">{text}</p> }.into_any());
        }
        if state.count.get() == 0 {
            return Some(view! { <p class="muted">"Add the first line below."</p> }.into_any());
        }
        let problems = state.sheet.with(|s| s.as_ref().map_or(0, Runsheet::problems));
        let lines = if problems == 1 { "line" } else { "lines" };
        (problems > 0)
            .then(|| view! { <p class="warn-text">{format!("Fix {problems} {lines} before running.")}</p> }.into_any())
    }
}

fn run_status(run: &RunsheetRun) -> AnyView {
    let class = match run.phase {
        Phase::Failed => "alarm",
        Phase::Done if run.is_clean() => "ok",
        Phase::AtHold | Phase::Paused | Phase::Stopped | Phase::Done => "warn",
        Phase::Running => "run",
    };
    let failure = run.result(run.at).filter(|_| run.phase == Phase::Failed).map(|r| r.note.clone());
    let by = (!run.is_over()).then(|| view! { <StartedBy/> });
    view! {
        <div class="sheet-status" role="status">
            <b class=format!("{class}-text")>{run.status()}</b>
            {by}
            {failure.map(|why| view! { <span class="muted">{why}</span> })}
            <span class=format!("bar {class}")>
                <i style=format!("transform:scaleX({:.3})", run.progress())></i>
            </span>
        </div>
    }
    .into_any()
}
