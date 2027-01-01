use firstbeep_core::language::{Action, complete, read_line};
use firstbeep_core::mission::Param;
use leptos::ev::KeyboardEvent;
use leptos::html::Input;
use leptos::prelude::*;

use crate::components::matches;

const SHOWN: usize = 6;
const WATCH: &str = "watch ";

#[derive(Clone, PartialEq)]
struct Suggestion {
    label: String,
    detail: String,
    /// New text of the whole line.
    text: String,
}

/// What could come next in a line.
fn suggest(line: &str) -> Vec<Suggestion> {
    let lower = line.to_lowercase();
    if lower.trim().is_empty() || lower.starts_with('#') || lower.starts_with("hold") {
        return vec![];
    }
    if lower.starts_with(WATCH) {
        return line.split_at_checked(WATCH.len()).map(|(_, names)| suggest_watch(names)).unwrap_or_default();
    }
    let usable = |text: &str| !text.starts_with("alert") && !text.starts_with("raw") && !text.ends_with("; ");
    let found = complete(line, None, &[], &[]).into_iter().filter_map(|c| match c.action {
        Action::Insert(text) if usable(&text) => Some(Suggestion { label: c.label, detail: c.detail, text }),
        _ => None,
    });
    found.take(SHOWN).collect()
}

/// Completes the last name in a list of parameters.
fn suggest_watch(names: &str) -> Vec<Suggestion> {
    let (before, last) = match names.rsplit_once(',') {
        Some((before, last)) => (format!("{before}, "), last.trim()),
        None => (String::new(), names.trim()),
    };
    if Param::by_path(last).is_some() {
        return vec![];
    }
    let found = Param::all().filter(|p| matches(last, &p.search_text())).take(SHOWN);
    let suggestion = |param: Param| Suggestion {
        label: param.path(),
        detail: param.name.into(),
        text: format!("{WATCH}{before}{}", param.path()),
    };
    found.map(suggestion).collect()
}

/// Text field for one line, with suggestions like in the command box.
#[component]
pub fn LineInput(
    #[prop(into)] value: Signal<String>,
    #[prop(into)] disabled: Signal<bool>,
    label: String,
    #[prop(optional)] placeholder: &'static str,
    on_input: Callback<String>,
    on_enter: Callback<()>,
    #[prop(optional)] node: NodeRef<Input>,
) -> impl IntoView {
    let is_open = RwSignal::new(false);
    let marked = RwSignal::new(None::<usize>);
    let list = Memo::new(move |_| if is_open.get() { suggest(&value.get()) } else { vec![] });
    let take = move |text: String| {
        on_input.run(text);
        marked.set(None);
    };
    let enter = move || {
        // A line with a mistake is completed, a good one is finished.
        let is_wrong = read_line(&value.get_untracked()).is_err();
        let row = marked.get_untracked().or(is_wrong.then_some(0));
        let chosen = row.and_then(|row| list.with_untracked(|l| l.get(row).map(|s| s.text.clone())));
        match chosen {
            Some(text) => take(text),
            None => on_enter.run(()),
        }
    };
    let press = move |e: KeyboardEvent| {
        let count = list.with_untracked(Vec::len);
        let step = |from: usize, by: usize| marked.update(|m| *m = (m.unwrap_or(from) + by).checked_rem(count));
        match e.key().as_str() {
            "ArrowDown" => step(count.saturating_sub(1), 1),
            "ArrowUp" => step(0, count.saturating_sub(1)),
            "Escape" => return is_open.set(false),
            "Enter" => enter(),
            _ => return,
        }
        e.prevent_default();
    };
    let row = move |(i, s): (usize, Suggestion)| {
        let is_marked = move || marked.get() == Some(i);
        view! {
            <li
                role="option"
                aria-selected=move || is_marked().to_string()
                class:on=is_marked
                on:pointerdown=move |e| e.prevent_default()
                on:click=move |_| take(s.text.clone())
            >
                <span class="mono">{s.label}</span><span class="muted grow">{s.detail}</span>
            </li>
        }
    };
    view! {
        <span class="line-in">
            <input
                node_ref=node
                type="text"
                class="mono"
                autocomplete="off"
                autocapitalize="off"
                spellcheck="false"
                aria-label=label
                placeholder=placeholder
                disabled=disabled
                prop:value=move || value.get()
                on:input=move |e| {
                    is_open.set(true);
                    take(event_target_value(&e));
                }
                on:focus=move |_| is_open.set(true)
                on:blur=move |_| {
                    is_open.set(false);
                    marked.set(None);
                }
                on:keydown=press
            />
            <Show when=move || list.with(|l| !l.is_empty())>
                <ul class="suggest below" role="listbox">
                    {move || list.get().into_iter().enumerate().map(row).collect_view()}
                </ul>
            </Show>
        </span>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn suggestions_fit_a_runsheet() {
        let texts = |line: &str| suggest(line).into_iter().map(|s| s.text).collect::<Vec<_>>();
        assert_eq!(texts("watch OBC.MODE, battery ch"), ["watch OBC.MODE, EPS.BAT_SOC"]);
        assert!(texts("watch OBC.MODE").is_empty() && texts("# heat").is_empty() && texts("hold on").is_empty());
        assert!(texts("a").iter().all(|t| !t.starts_with("alert")));
        assert!(texts("heat")[0].starts_with("EPS.SET_HEATER"));
    }
}
