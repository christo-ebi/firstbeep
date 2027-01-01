//! The command box at the foot of every page. On the page of a subsystem, it is
//! about that subsystem.
//!
//! - this file: the input field, its keys and the send button
//! - `suggestions`: the list above it, and moving through it
//! - `status`: the line below it, which says what Enter will do
//! - `progress`: what was started last, and a queue before it is started
//! - `fold`: when it is open, and when it is small
//! - `pill`: what is left of it then
//! - `ideas`: the menu behind the plus button

mod fold;
mod ideas;
mod pill;
mod progress;
mod status;
mod suggestions;

use firstbeep_core::language::{Action, Completion, Entry, complete, read_entry};
use firstbeep_core::mission::Subsystem;
use leptos::ev::KeyboardEvent;
use leptos::html::Input;
use leptos::prelude::*;
use leptos_router::NavigateOptions;
use leptos_router::hooks::use_navigate;

use crate::browser;
use crate::components::{SendButton, icon, param_href, subsystem_href};
use crate::folder::use_path;
use crate::link::note_unsent;
use crate::state::{Ctx, use_ctx};
use fold::Fold;
use ideas::IdeasMenu;
use pill::Pill;
use progress::{LastCommand, QueueProgress, Review};
use status::Status;
pub use status::release_text;
use suggestions::Suggestions;

const MAX_SUGGESTIONS: usize = 8;

/// What the parts of the command box share.
#[derive(Clone, Copy)]
struct BoxState {
    ctx: Ctx,
    fold: Fold,
    subsystem: Signal<Option<Subsystem>>,
    input: NodeRef<Input>,
    /// What the text means, or what is wrong with it.
    entry: Memo<Result<Entry, String>>,
    suggestions: Memo<Vec<Completion>>,
    is_open: RwSignal<bool>,
    /// Row of the list that is marked.
    marked: RwSignal<usize>,
    /// The user moved through the list, so Enter takes the marked row.
    has_moved: RwSignal<bool>,
    /// Position in the earlier entries while going through them.
    recalled: RwSignal<Option<usize>>,
    asks_to_hold: RwSignal<bool>,
    is_critical: Memo<bool>,
    is_blocked: Signal<bool>,
}

impl BoxState {
    fn new(ctx: Ctx, subsystem: Signal<Option<Subsystem>>) -> BoxState {
        let draft = ctx.desk.draft;
        let entry = Memo::new(move |_| read_entry(&draft.get(), subsystem.get()));
        let suggestions = Memo::new(move |_| {
            let (favourites, recent) = (ctx.desk.favourites.get(), ctx.desk.recent.get());
            let mut list = complete(&draft.get(), subsystem.get(), &favourites, &recent);
            list.truncate(MAX_SUGGESTIONS);
            list
        });
        let is_blocked = Signal::derive(move || {
            let is_view_only = ctx.view_only().is_some();
            entry.with(|entry| match entry {
                Ok(Entry::Note(_)) => is_view_only && note_unsent().is_some(),
                Ok(_) if is_view_only => true,
                Ok(Entry::Queue(_)) => ctx.runs.is_busy(),
                Ok(Entry::Command(request)) => request.at.is_some_and(|at| at.resolve(ctx.now.get()).is_err()),
                Ok(other) => !other.can_run(),
                Err(_) => true,
            })
        });
        let state = BoxState {
            ctx,
            fold: Fold::new(ctx),
            subsystem,
            input: NodeRef::new(),
            entry,
            suggestions,
            is_open: RwSignal::new(false),
            marked: RwSignal::new(0),
            has_moved: RwSignal::new(false),
            recalled: RwSignal::new(None),
            asks_to_hold: RwSignal::new(false),
            is_critical: Memo::new(move |_| entry.with(|e| e.as_ref().is_ok_and(Entry::is_critical))),
            is_blocked,
        };
        // Any change starts the list from the top.
        Effect::new(move |_| {
            draft.track();
            state.marked.set(0);
            state.has_moved.set(false);
            state.asks_to_hold.set(false);
        });
        Effect::new(move |before: Option<u32>| {
            let now = ctx.desk.focus_requests.get();
            if before.is_some_and(|b| b != now) {
                state.fold.open();
                // It can only take the focus once it is there.
                request_animation_frame(move || {
                    state.focus();
                    state.is_open.try_set(true);
                });
            }
            now
        });
        state
    }

    fn focus(self) {
        if let Some(input) = self.input.get_untracked() {
            let _ = input.focus();
        }
    }

    /// Replaces the text and goes on typing.
    fn write(self, text: String) {
        self.recalled.set(None);
        self.ctx.desk.draft.set(text);
        self.focus();
    }

    fn clear(self) {
        self.ctx.desk.draft.set(String::new());
        self.recalled.set(None);
        self.is_open.set(false);
    }

    /// Does what the text says.
    fn run(self) {
        let Ok(entry) = self.entry.get_untracked() else { return };
        if self.is_blocked.get_untracked() {
            return;
        }
        let text = self.ctx.desk.draft.get_untracked().trim().to_string();
        self.ctx.run_entry(entry, text, self.subsystem.get_untracked());
        self.clear();
    }

    fn move_mark(self, down: bool) {
        let count = self.suggestions.with_untracked(Vec::len);
        // The first press marks the first row, unless Enter would run the text.
        let is_first = !self.has_moved.get_untracked() && self.entry.with_untracked(Result::is_ok);
        self.is_open.set(true);
        self.has_moved.set(true);
        self.marked.update(|row| {
            let step = if down { 1 } else { count.saturating_sub(1) };
            *row = if down && is_first { 0 } else { (*row + step).checked_rem(count).unwrap_or(0) };
        });
    }

    /// Goes through earlier entries.
    fn recall(self, older: bool) {
        let recent = self.ctx.desk.recent.get_untracked();
        let to = match (self.recalled.get_untracked(), older) {
            (None, true) => recent.len().checked_sub(1),
            (Some(at), true) => Some(at.saturating_sub(1)),
            (Some(at), false) => Some(at + 1).filter(|next| *next < recent.len()),
            (None, false) => None,
        };
        self.recalled.set(to);
        self.ctx.desk.draft.set(to.and_then(|at| recent.get(at).cloned()).unwrap_or_default());
    }
}

/// Carries out what a suggestion stands for.
fn take_suggestion(state: BoxState) -> Callback<Completion> {
    let navigate = StoredValue::new_local(use_navigate());
    Callback::new(move |chosen: Completion| {
        let address = match chosen.action {
            Action::Insert(text) => return state.write(text),
            Action::OpenSubsystem(subsystem) => subsystem_href(subsystem),
            Action::OpenParam(param) => param_href(param),
        };
        state.clear();
        if let Some(input) = state.input.get_untracked() {
            let _ = input.blur();
        }
        navigate.with_value(|go| go(&address, NavigateOptions::default()));
    })
}

/// Takes the marked suggestion.
fn take_marked(state: BoxState, take: Callback<Completion>) {
    let marked = state.marked.get_untracked();
    if let Some(chosen) = state.suggestions.with_untracked(|list| list.get(marked).cloned()) {
        take.run(chosen);
    }
}

fn press_enter(state: BoxState, take: Callback<Completion>) {
    let uses_mark = state.has_moved.get_untracked() && state.is_open.get_untracked();
    if state.entry.with_untracked(Result::is_err) || uses_mark {
        take_marked(state, take);
    } else if state.is_critical.get_untracked() && !state.is_blocked.get_untracked() {
        // A key press is too easy to make by mistake.
        state.asks_to_hold.set(true);
        browser::focus(".cmdbox .send");
    } else {
        state.run();
    }
}

fn press_key(state: BoxState, take: Callback<Completion>, e: &KeyboardEvent) {
    let has_list = state.suggestions.with_untracked(|list| !list.is_empty());
    let is_empty = state.ctx.desk.draft.with_untracked(String::is_empty);
    let is_recalling = state.recalled.get_untracked().is_some();
    match e.key().as_str() {
        "ArrowUp" if is_recalling || (is_empty && !state.has_moved.get_untracked()) => state.recall(true),
        "ArrowDown" if is_recalling => state.recall(false),
        "ArrowDown" if has_list => state.move_mark(true),
        "ArrowUp" if has_list => state.move_mark(false),
        "Tab" if has_list && !is_empty && !e.shift_key() && state.is_open.get_untracked() => take_marked(state, take),
        "Enter" => press_enter(state, take),
        "Escape" if state.is_open.get_untracked() && has_list => return state.is_open.set(false),
        "Escape" => return state.fold.close(),
        _ => return,
    }
    e.prevent_default();
}

#[component]
pub fn CommandBox() -> impl IntoView {
    let ctx = use_ctx();
    let path = use_path();
    let subsystem = Memo::new(move |_| path.with(|path| path.strip_prefix("/subsystem/").and_then(Subsystem::by_key)));
    let subsystem: Signal<Option<Subsystem>> = subsystem.into();
    let state = BoxState::new(ctx, subsystem);
    let take = take_suggestion(state);
    let fold = state.fold;
    let is_small = Memo::new(move |_| fold.is_small());
    let keep = move || if fold.is_kept() { "Open only when used" } else { "Keep open" };
    let draft = ctx.desk.draft;
    let is_view_only = Memo::new(move |_| ctx.view_only().is_some());
    let placeholder = move || {
        let place = subsystem.get().map_or("the bench", |subsystem| subsystem.name);
        if is_view_only.get() { format!("Search {place}") } else { format!("Command or search {place}") }
    };
    let type_text = move |e| {
        state.recalled.set(None);
        draft.set(event_target_value(&e));
        state.is_open.set(true);
    };
    let is_storable =
        move || state.entry.with(|e| matches!(e, Ok(Entry::Command(_) | Entry::Queue(_) | Entry::Raw(_))));
    let is_favourite =
        Memo::new(move |_| ctx.desk.favourites.with(|list| draft.with(|text| list.iter().any(|f| f == text.trim()))));
    view! {
        <div class="cmdbox-wrap" class:small=is_small on:focusout=move |e| fold.lose_focus(&e)>
            <Show when=move || is_small.get()><Pill/></Show>
            <div
                class="cmdbox"
                class:open=state.is_open
                class:looking=is_view_only
                on:pointerenter=move |_| fold.enter()
                on:pointerleave=move |e| fold.leave(&e)
            >
                <Suggestions state=state on_take=take/>
                <QueueProgress/>
                <LastCommand/>
                <Review state=state/>
                <input
                    node_ref=state.input
                    id="cmd"
                    type="text"
                    autocomplete="off"
                    autocapitalize="off"
                    spellcheck="false"
                    aria-label="Command or search"
                    placeholder=placeholder
                    prop:value=move || draft.get()
                    on:input=type_text
                    on:focus=move |_| state.is_open.set(true)
                    on:click=move |_| state.is_open.set(true)
                    on:blur=move |_| state.is_open.set(false)
                    on:keydown=move |e| press_key(state, take, &e)
                />
                <button
                    type="button"
                    class="icon-btn small box-pin"
                    aria-label=keep
                    title=keep
                    aria-pressed=move || fold.is_kept().to_string()
                    on:click=move |_| fold.toggle()
                >
                    {move || icon(if fold.is_kept() { "down" } else { "pin" })}
                </button>
                <div class="cmd-foot">
                    <IdeasMenu state=state/>
                    <div class="grow"><Status state=state/></div>
                    <Show when=is_storable>
                        <button
                            type="button"
                            class="icon-btn round star"
                            class:on=is_favourite
                            aria-pressed=move || is_favourite.get().to_string()
                            aria-label="Favourite"
                            title="Keep as a favourite"
                            on:pointerdown=move |e| e.prevent_default()
                            on:click=move |_| ctx.desk.toggle_favourite(draft.get_untracked().trim())
                        >
                            {icon("star")}
                        </button>
                    </Show>
                    <SendButton
                        round=true
                        is_critical=state.is_critical
                        disabled=state.is_blocked
                        on_send=Callback::new(move |()| state.run())
                    />
                </div>
            </div>
        </div>
    }
}
