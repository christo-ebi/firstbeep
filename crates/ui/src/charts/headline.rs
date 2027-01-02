use firstbeep_cards::words;
use firstbeep_core::format;
use firstbeep_core::mission::{Param, Subsystem};
use leptos::prelude::*;

use super::go_to_time::GoToTime;
use super::view::ChartView;
use crate::components::{HealthChip, ParamMenu, go_to_param, icon};
use crate::state::{Topic, use_ctx};

/// Name, value and state of the parameter that a chart is about.
#[component]
pub fn Headline(param: Param, view: ChartView, #[prop(into)] subsystems: Signal<Vec<Subsystem>>) -> impl IntoView {
    let ctx = use_ctx();
    let go = go_to_param();
    let value = ctx.live_value(param);
    let health = ctx.memo(Topic::Values, move |ground| ground.health.of(param));
    let received = ctx.memo(Topic::Values, move |ground| ground.history.last_received(param).map(|(t, _)| t));
    let trend = move || {
        let window = view.window.get();
        let change = ctx.read(Topic::Values, |ground| {
            let (from, to) = window.edges(ground.history.last_t());
            // The value beside it is live, so it has to be the end, unless the past is in view.
            let latest = if window.end.is_none() { ground.history.latest(param) } else { f64::NAN };
            words::change(ground.history.between(param, from, to), latest)
        });
        let change = change.filter(|_| param.is_number())?;
        let (sign, arrow) = if change >= 0.0 { ("+", "rise") } else { ("", "fall") };
        Some(view! {
            <em class="num">
                {format!("{sign}{}", param.text(change))}{icon(arrow)}{format!("in {}", format::span(window.span))}
            </em>
        })
    };
    let when = move || match (view.window.get(), received.get()) {
        (window, _) if window.end.is_some() => {
            let (from, to) = window.edges(0.0);
            let (from, to) = (format::clock(from), format::clock(to));
            format!("Chart shows {from} to {to} UTC. The value above is live.")
        }
        (_, Some(t)) => format!("Live, last sample {} UTC", format::clock(t)),
        _ => "No data received".into(),
    };
    view! {
        <header class="chart-head">
            <div class="grow">
                <ParamMenu value=param on_choose=Callback::new(move |chosen| go.run((chosen, true)))/>
                <p class="hero">
                    <strong class="num">{move || param.number(value.get())}</strong><span>{param.eng}</span>{trend}
                </p>
                <p class="when num">{when}" "<GoToTime subsystems=subsystems on_go=Callback::new(move |t| view.jump_to(t)) is_link=true/></p>
                {param.formula.as_ref().map(|formula| {
                    view! { <p class="when">"Worked out on the ground: "<code>{formula.text}</code></p> }
                })}
            </div>
            <HealthChip health=health/>
        </header>
    }
}
