//! The Telemetry page: live values of all parameters. What goes beyond that is in
//! `options`, and off until someone asks for it.

mod options;
mod peek;

use std::time::Duration;

use firstbeep_cards::{Window, words};
use firstbeep_core::format;
use firstbeep_core::ground::Ground;
use firstbeep_core::mission::{Health, Param, Scope};
use leptos::prelude::*;

use crate::browser;
use crate::cards::drawing;
use crate::components::{
    HealthChip, LimitBar, LimitHelp, PageHead, ScopePills, SearchField, Spark, app_tag, go_to_param, matches,
    param_href,
};
use crate::folder::in_folder;
use crate::state::{Topic, use_ctx};
use options::{Options, OptionsMenu, Order};
use peek::{Peek, PeekChart};

/// Seconds between two looks at hours of values, and between two orders of rows.
const SLOWLY: i64 = 5;
/// Rows look at hours of values one after the other, so that none holds up the page.
const TURNS: u32 = 40;
const APART: Duration = Duration::from_millis(50);

#[component]
pub fn TelemetryPage() -> impl IntoView {
    let search = RwSignal::new(String::new());
    let scope = RwSignal::new(Scope::default());
    let options = RwSignal::new(Options::saved());
    view! {
        <div class="page">
            <PageHead title="Telemetry" text="Live values from every subsystem. Select one to see its history."/>
            <div class="filters">
                <SearchField text=search label="Search parameters"/>
                <ScopePills chosen=scope subsystem=None/>
                <OptionsMenu options=options/>
            </div>
            <TelemetryTable scope=scope search=search options=options/>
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
    #[prop(into, default = Signal::from(Options::USUAL))] options: Signal<Options>,
) -> impl IntoView {
    let ctx = use_ctx();
    let peek = Peek::new();
    let minutes = Memo::new(move |_| options.get().minutes);
    let has_change = Memo::new(move |_| options.get().has_change);
    let moment = ctx.memo(Topic::Values, |ground| ground.history.last_t() as i64 / SLOWLY);
    let next_place = StoredValue::new(0u32);
    let listed = Memo::new(move |_| {
        let fits = |p: &Param| scope.get().includes(p.app) && matches(&search.get(), &p.search_text());
        Param::all().filter(fits).collect::<Vec<_>>()
    });
    let rows = Memo::new(move |_| {
        let Options { order, minutes, .. } = options.get();
        if order == Order::Usual {
            return listed.get();
        }
        moment.get();
        ctx.peek(|ground| sorted(ground, listed.get(), order, minutes))
    });
    view! {
        <div class="card flush">
            <table class="grid tm">
                <thead>
                    <tr>
                        <th>"Parameter"</th>
                        <th class="r">"Value"</th>
                        <th class="hide-s">{move || format!("Last {}", format::span(f64::from(minutes.get()) * 60.0))}</th>
                        <Show when=move || has_change.get()><th class="r">"Change"</th></Show>
                        <th class="hide-s">"Limits "<LimitHelp/></th>
                        <th>"State"</th>
                        <th class="r hide-m">"Updated"</th>
                    </tr>
                </thead>
                <tbody>
                    <For
                        each=move || rows.get()
                        key=|param| *param
                        children=move |param| {
                            let place = next_place.get_value();
                            next_place.set_value(place.wrapping_add(1));
                            view! { <Row param=param selected=selected options=options moment=in_turn(moment, place) peek=peek/> } }
                    />
                </tbody>
            </table>
            <Show when=move || rows.with(Vec::is_empty)>
                <p class="empty">"No parameter matches “"{move || search.get()}"”."</p>
            </Show>
        </div>
        <PeekChart peek=peek minutes=minutes/>
    }
}

/// The same as `moment`, a little later for each row.
fn in_turn(moment: Memo<i64>, place: u32) -> RwSignal<i64> {
    let own = RwSignal::new(moment.get_untracked());
    Effect::new(move |before: Option<()>| {
        let now = moment.get();
        if before.is_some() {
            set_timeout(
                move || {
                    // The row may be gone by then.
                    let _ = own.try_set(now);
                },
                APART * (place % TURNS),
            );
        }
    });
    own
}

/// Rows with the most interesting ones first. What cannot be compared comes last, in
/// the usual order.
fn sorted(ground: &Ground, mut params: Vec<Param>, order: Order, minutes: u16) -> Vec<Param> {
    let rank = |param: &Param| match order {
        Order::Usual => None,
        Order::Room => param.closeness(ground.history.latest(*param)),
        Order::Change => {
            let window = Window::last(&ground.history, minutes);
            let change = words::change(window.values(&ground.history, *param).1).filter(|_| param.is_number())?;
            // Volts and degrees are compared by the room that each has.
            let [_, low, high, _] = param.limits;
            let room = [high - low, high, low].into_iter().find(|room| !room.is_nan() && *room != 0.0);
            Some((change / room.unwrap_or(change.abs().max(1.0) * 100.0)).abs())
        }
    };
    params.sort_by_cached_key(|param| std::cmp::Reverse(rank(param).map(|rank| (rank * 1e6) as i64)));
    params
}

#[component]
fn Row(
    param: Param,
    selected: Signal<Option<Param>>,
    options: Signal<Options>,
    /// Changes slowly, for what looks at hours of values.
    moment: RwSignal<i64>,
    peek: Peek,
) -> impl IntoView {
    let ctx = use_ctx();
    let go = go_to_param();
    let value = ctx.last_value(param);
    let received = ctx.memo(Topic::Values, move |ground| ground.history.last_received(param).map(|(t, _)| t));
    let health = ctx.memo(Topic::Values, move |ground| ground.health.of(param));
    let has = move |what: fn(Options) -> bool| Memo::new(move |_| what(options.get()));
    let has_usual_curves = has(Options::has_usual_curves);
    let has_change = has(|own| own.has_change);
    let has_reach = has(|own| own.has_reach);
    let minutes = Memo::new(move |_| options.get().minutes);
    let over_time = move |read: fn(&[f64]) -> Option<(f64, f64)>| {
        moment.get();
        let minutes = minutes.get();
        ctx.peek(|ground| read(Window::last(&ground.history, minutes).values(&ground.history, param).1))
    };
    let change = move || {
        let change = over_time(|values| words::change(values).map(|change| (change, 0.0)));
        change.filter(|_| param.is_number()).map(|(change, _)| words::signed(param, change))
    };
    let reach = Signal::derive(move || {
        moment.get();
        let minutes = minutes.get();
        let went = |ground: &Ground| Window::last(&ground.history, minutes).range(&ground.history, param);
        ctx.peek(went).filter(|_| has_reach.get())
    });
    let curve = move || {
        moment.get();
        ctx.peek(|ground| firstbeep_cards::spark(ground, param, minutes.get())).as_ref().map(drawing)
    };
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
            on:pointerenter=move |e| if options.get_untracked().has_peek { peek.enter(param, &e) }
            on:pointerleave=move |_| peek.leave()
        >
            <td>
                <a href=in_folder(&param_href(param)) class="row-link">
                    <b>{param.name}</b><small class="mono">{param.path()}{app_tag(param.app)}</small>
                </a>
            </td>
            <td class="r num value">{move || param.number(value.get())}" "<small>{param.eng}</small></td>
            <td class="hide-s">
                <Show when=move || has_usual_curves.get() fallback=move || view! { <div class="long-spark">{curve}</div> }>
                    <Spark param=param/>
                </Show>
            </td>
            <Show when=move || has_change.get()><td class="r num">{change}</td></Show>
            <td class="hide-s"><LimitBar param=param value=value reach=reach/></td>
            <td><HealthChip health=health/></td>
            <td class="r num muted hide-m">{age}</td>
        </tr>
    }
}
