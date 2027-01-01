use firstbeep_core::mission::messages::address;
use firstbeep_core::mission::{App, Scope, Subsystem};
use leptos::prelude::*;

use super::Choice;

/// Filter by subsystem, then by app where the subsystem has several. On subsystem
/// pages, where `subsystem` is set, only the apps are offered.
#[component]
pub fn ScopePills(chosen: RwSignal<Scope>, #[prop(into)] subsystem: Signal<Option<Subsystem>>) -> impl IntoView {
    let shown_subsystem = Memo::new(move |_| subsystem.get().or(chosen.get().subsystem));
    let apps = Memo::new(move |_| match shown_subsystem.get() {
        Some(subsystem) if subsystem.has_several_apps() => subsystem.apps().collect::<Vec<_>>(),
        _ => vec![],
    });
    // An app of another subsystem would leave the list empty.
    Effect::new(move |before: Option<Option<Subsystem>>| {
        let now = subsystem.get();
        if before.is_some_and(|b| b != now) {
            chosen.update(|scope| scope.app = None);
        }
        now
    });
    let subsystem_is = move |subsystem: Option<Subsystem>| Signal::derive(move || chosen.get().subsystem == subsystem);
    let app_is = move |app: Option<App>| Signal::derive(move || chosen.get().app == app);
    view! {
        <Show when=move || subsystem.get().is_none()>
            <div class="pills" role="group" aria-label="Subsystem">
                <Choice is_on=subsystem_is(None) on_choose=move || chosen.set(Scope::default())>"All"</Choice>
                {Subsystem::all()
                    .map(|subsystem| {
                        let choose = move || chosen.set(Scope { subsystem: Some(subsystem), app: None });
                        view! { <Choice is_on=subsystem_is(Some(subsystem)) on_choose=choose title=subsystem.name>{subsystem.key}</Choice> }
                    })
                    .collect_view()}
            </div>
        </Show>
        <Show when=move || apps.with(|a| !a.is_empty())>
            <div class="pills app-pills" role="group" aria-label="App">
                <Choice is_on=app_is(None) on_choose=move || chosen.update(|s| s.app = None)>"All apps"</Choice>
                {move || {
                    apps.get()
                        .into_iter()
                        .map(|app| {
                            let choose = move || chosen.update(|s| s.app = Some(app));
                            view! {
                                <Choice is_on=app_is(Some(app)) on_choose=choose title=address(app)>
                                    {app.name}
                                    <em class="mono">{short_address(app)}</em>
                                </Choice>
                            }
                        })
                        .collect_view()
                }}
            </div>
        </Show>
    }
}

/// The number in an address, without the words before it.
fn short_address(app: App) -> String {
    address(app).split(' ').next_back().unwrap_or_default().to_string()
}

/// The page's own subsystem if it has one, otherwise the chosen filter.
pub fn scope_of(subsystem: Signal<Option<Subsystem>>, chosen: RwSignal<Scope>) -> Signal<Scope> {
    Signal::derive(move || Scope { subsystem: subsystem.get().or(chosen.get().subsystem), app: chosen.get().app })
}

/// Name of the app, where its subsystem has several.
pub fn app_tag(app: App) -> impl IntoView {
    app.subsystem.has_several_apps().then(|| view! { <span class="app-tag" title=address(app)>{app.name}</span> })
}
