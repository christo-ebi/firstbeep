use firstbeep_core::mission::{Command, Scope, Subsystem};
use leptos::prelude::*;

use crate::browser;
use crate::components::{ScopePills, SearchField, app_tag, matches};
use crate::state::{Ctx, use_ctx};

/// The commands to choose from. `current` is the chosen one, or the first.
#[component]
pub fn Catalogue(
    subsystem: Signal<Option<Subsystem>>,
    chosen_scope: RwSignal<Scope>,
    scope: Signal<Scope>,
    current: RwSignal<Option<Command>>,
) -> impl IntoView {
    let search = RwSignal::new(String::new());
    let found = Memo::new(move |_| {
        let fits = |c: &Command| scope.get().includes(c.app) && matches(&search.get(), &c.search_text());
        Command::offered().filter(fits).collect::<Vec<_>>()
    });
    Effect::new(move |_| {
        let first = found.with(|f| f.first().copied());
        let is_listed = current.with_untracked(|c| c.is_some_and(|c| found.with(|f| f.contains(&c))));
        if !is_listed {
            current.set(first);
        }
    });
    view! {
        <div class="card flush catalog">
            <SearchField text=search label="Find a command"/>
            <div class="catalog-filter"><ScopePills chosen=chosen_scope subsystem=subsystem/></div>
            <ul>
                <For
                    each=move || found.get()
                    key=|command| *command
                    children=move |command| view! { <Row command=command current=current/> }
                />
            </ul>
            <Show when=move || found.with(Vec::is_empty)><p class="empty">"No command matches."</p></Show>
        </div>
    }
}

#[component]
fn Row(command: Command, current: RwSignal<Option<Command>>) -> impl IntoView {
    let ctx = use_ctx();
    let is_on = move || current.get() == Some(command);
    let choose = move |_| {
        current.set(Some(command));
        reveal_form(ctx);
    };
    view! {
        <li>
            <button type="button" class:on=is_on aria-pressed=move || is_on().to_string() on:click=choose>
                <span>
                    <b>{command.title}</b>
                    <small class="mono">{command.path()}{app_tag(command.app)}</small>
                </span>
                {command.critical.then(|| view! { <span class="tag">"Critical"</span> })}
            </button>
        </li>
    }
}

/// On narrow screens the form is below the list, so bring it into view.
fn reveal_form(ctx: Ctx) {
    if ctx.settings.is_narrow.get_untracked() {
        request_animation_frame(|| {
            if let Some(form) = browser::find(".split .form") {
                form.scroll_into_view_with_bool(false);
            }
        });
    }
}
