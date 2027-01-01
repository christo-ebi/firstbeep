use firstbeep_core::mission::messages::address;
use firstbeep_core::mission::{App, Scope, Unit};
use leptos::prelude::*;

use super::Choice;

/// Filter by subsystem, then by app where the subsystem has several. On unit
/// pages, where `unit` is set, only the apps are offered.
#[component]
pub fn ScopePills(chosen: RwSignal<Scope>, #[prop(into)] unit: Signal<Option<Unit>>) -> impl IntoView {
    let shown_unit = Memo::new(move |_| unit.get().or(chosen.get().unit));
    let apps = Memo::new(move |_| match shown_unit.get() {
        Some(unit) if unit.has_several_apps() => unit.apps().collect::<Vec<_>>(),
        _ => vec![],
    });
    // An app of another unit would leave the list empty.
    Effect::new(move |before: Option<Option<Unit>>| {
        let now = unit.get();
        if before.is_some_and(|b| b != now) {
            chosen.update(|scope| scope.app = None);
        }
        now
    });
    let unit_is = move |unit: Option<Unit>| Signal::derive(move || chosen.get().unit == unit);
    let app_is = move |app: Option<App>| Signal::derive(move || chosen.get().app == app);
    view! {
        <Show when=move || unit.get().is_none()>
            <div class="pills" role="group" aria-label="Subsystem">
                <Choice is_on=unit_is(None) on_choose=move || chosen.set(Scope::default())>"All"</Choice>
                {Unit::all()
                    .map(|unit| {
                        let choose = move || chosen.set(Scope { unit: Some(unit), app: None });
                        view! { <Choice is_on=unit_is(Some(unit)) on_choose=choose title=unit.name>{unit.key}</Choice> }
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

/// The page's own unit if it has one, otherwise the chosen filter.
pub fn scope_of(unit: Signal<Option<Unit>>, chosen: RwSignal<Scope>) -> Signal<Scope> {
    Signal::derive(move || Scope { unit: unit.get().or(chosen.get().unit), app: chosen.get().app })
}

/// Name of the app, where its unit has several.
pub fn app_tag(app: App) -> impl IntoView {
    app.unit.has_several_apps().then(|| view! { <span class="app-tag" title=address(app)>{app.name}</span> })
}
