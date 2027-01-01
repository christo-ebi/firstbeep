use firstbeep_core::mission::{Param, Subsystem};
use leptos::html::Div;
use leptos::prelude::*;

use crate::components::{SearchField, TickRow, icon, matches, place_popover};
use crate::state::ChartLine;
use crate::state::series::{MAX_LINES, toggle};

/// Button with a searchable list of every parameter on the bench, grouped by
/// subsystem. `lead` is always on the chart and therefore not offered.
#[component]
pub fn ComparePicker(
    lines: RwSignal<Vec<ChartLine>>,
    #[prop(into)] lead: Signal<Option<Param>>,
    /// A large button for the Compare page.
    is_wide: bool,
) -> impl IntoView {
    let search = RwSignal::new(String::new());
    let popover = NodeRef::<Div>::new();
    let count = move || lines.with(Vec::len) + usize::from(lead.get().is_some());
    let is_full = Memo::new(move |_| count() >= MAX_LINES);
    let id = if is_wide { "pick-wide" } else { "pick" };
    let badge = move || {
        let count = lines.with(Vec::len);
        (!is_wide && count > 0).then(|| view! { <em class="count">{count}</em> })
    };
    let note = move || {
        if is_full.get() {
            format!("{MAX_LINES} is the most that stays readable. Remove one to add another.")
        } else {
            format!("{} of {MAX_LINES} chosen", count())
        }
    };
    let label = if is_wide { view! { {icon("plus")}"Add parameter" }.into_any() } else { "Compare".into_any() };
    let group = move |subsystem: Subsystem| {
        let found = Memo::new(move |_| {
            let params = subsystem.apps().flat_map(|app| app.params()).filter(|p| Some(*p) != lead.get());
            params.filter(|p| matches(&search.get(), &p.search_text())).collect::<Vec<_>>()
        });
        view! {
            <Show when=move || found.with(|f| !f.is_empty())>
                <p class="nav-label">{subsystem.name}</p>
                <For
                    each=move || found.get()
                    key=|param| *param
                    children=move |param| {
                        let is_on = Memo::new(move |_| lines.with(|l| l.iter().any(|line| line.param == param)));
                        let choose = move || lines.update(|l| toggle(l, param, lead.get_untracked()));
                        let disabled = Signal::derive(move || is_full.get() && !is_on.get());
                        view! {
                            <TickRow is_on=is_on on_toggle=choose disabled=disabled>
                                <span class="grow">{param.name}</span>
                                <small class="mono">{short_name(param)}</small>
                            </TickRow>
                        }
                    }
                />
            </Show>
        }
    };
    view! {
        <button
            type="button"
            class="btn"
            class:solid=is_wide
            popovertarget=id
            on:click=move |e| place_popover(&e, &popover)
        >
            {label}{badge}{(!is_wide).then(|| icon("down"))}
        </button>
        <div node_ref=popover id=id popover="auto" class="pop picker-pop">
            <SearchField text=search label="Search all subsystems"/>
            <p class="pop-note">{note}</p>
            <div class="scroll">{Subsystem::all().map(group).collect_view()}</div>
        </div>
    }
}

/// The ID, with the app where the subsystem has several.
fn short_name(param: Param) -> String {
    if param.app.subsystem.has_several_apps() { format!("{} {}", param.app.key, param.id) } else { param.id.into() }
}
