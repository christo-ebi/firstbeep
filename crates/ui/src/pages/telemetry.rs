use firstbeep_core::format;
use firstbeep_core::mission::{Health, Param, Scope};
use leptos::prelude::*;

use crate::browser;
use crate::components::{
    HealthChip, LimitBar, LimitHelp, PageHead, ScopePills, SearchField, Spark, app_tag, go_to_param, matches,
    param_href,
};
use crate::folder::in_folder;
use crate::state::{Topic, use_ctx};

#[component]
pub fn TelemetryPage() -> impl IntoView {
    let search = RwSignal::new(String::new());
    let scope = RwSignal::new(Scope::default());
    view! {
        <div class="page">
            <PageHead title="Telemetry" text="Live values from every subsystem. Select one to see its history."/>
            <div class="filters">
                <SearchField text=search label="Search parameters"/>
                <ScopePills chosen=scope subsystem=None/>
            </div>
            <TelemetryTable scope=scope search=search/>
        </div>
    }
}

/// Live values, one row per parameter.
#[component]
pub fn TelemetryTable(
    #[prop(into)] scope: Signal<Scope>,
    #[prop(into)] search: Signal<String>,
    /// Row to mark as shown in the chart.
    #[prop(into, default = Signal::from(None))]
    selected: Signal<Option<Param>>,
) -> impl IntoView {
    let rows = Memo::new(move |_| {
        let fits = |p: &Param| scope.get().includes(p.app) && matches(&search.get(), &p.search_text());
        Param::all().filter(fits).collect::<Vec<_>>()
    });
    view! {
        <div class="card flush">
            <table class="grid tm">
                <thead>
                    <tr>
                        <th>"Parameter"</th>
                        <th class="r">"Value"</th>
                        <th class="hide-s">"Last 2 min"</th>
                        <th class="hide-s">"Limits "<LimitHelp/></th>
                        <th>"State"</th>
                        <th class="r hide-m">"Updated"</th>
                    </tr>
                </thead>
                <tbody>
                    <For
                        each=move || rows.get()
                        key=|param| *param
                        children=move |param| view! { <Row param=param selected=selected/> }
                    />
                </tbody>
            </table>
            <Show when=move || rows.with(Vec::is_empty)>
                <p class="empty">"No parameter matches “"{move || search.get()}"”."</p>
            </Show>
        </div>
    }
}

#[component]
fn Row(param: Param, selected: Signal<Option<Param>>) -> impl IntoView {
    let ctx = use_ctx();
    let go = go_to_param();
    let value = ctx.last_value(param);
    let received = ctx.memo(Topic::Values, move |ground| ground.history.last_received(param).map(|(t, _)| t));
    let health = ctx.memo(Topic::Values, move |ground| ground.health.of(param));
    // The whole row can be clicked. Clicks on its links are already handled.
    let click = move |e: leptos::ev::MouseEvent| {
        if !e.default_prevented() && !e.ctrl_key() && !e.meta_key() && !browser::is_selecting_text() {
            go.run((param, false));
        }
    };
    // A value belongs to the second that has just passed.
    let age = move || received.get().map_or("Never".to_string(), |t| format::ago(ctx.now.get() - t - 1.0));
    view! {
        <tr
            class="go"
            class:on=move || selected.get() == Some(param)
            class:is-stale=move || health.get() == Health::Stale
            on:click=click
        >
            <td>
                <a href=in_folder(&param_href(param)) class="row-link">
                    <b>{param.name}</b><small class="mono">{param.path()}{app_tag(param.app)}</small>
                </a>
            </td>
            <td class="r num value">{move || param.number(value.get())}" "<small>{param.eng}</small></td>
            <td class="hide-s"><Spark param=param/></td>
            <td class="hide-s"><LimitBar param=param value=value/></td>
            <td><HealthChip health=health/></td>
            <td class="r num muted hide-m">{age}</td>
        </tr>
    }
}
