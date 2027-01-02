use firstbeep_cards::numbers::lowest_and_highest;
use firstbeep_cards::panels;
use firstbeep_core::mission::Param;
use leptos::prelude::*;

use super::Tool;
use super::panel::Panel;
use crate::charts::view::ChartView;
use crate::components::Choice;
use crate::state::{Topic, use_ctx};

const HELP: &str = "Move the limit and see how often it would have warned. A value counts once it has been beyond the \
                    limit for three samples, as for real limits. Nothing is changed: to use a limit, write it into the \
                    mission file.";

/// A limit that is being tried.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Trial {
    pub limit: f64,
    pub is_high: bool,
}

/// How often another limit would have warned.
#[component]
pub fn TrialPanel(param: Param, view: ChartView) -> impl IntoView {
    let ctx = use_ctx();
    let [_, low, high, _] = param.limits;
    let known = ctx.peek(|ground| lowest_and_highest(ground.history.since(param, ground.history.first_t())));
    // The real limits are always within reach.
    let limits = param.limits.iter().copied().filter(|limit| !limit.is_nan());
    let (least, most) =
        limits.fold(known.unwrap_or((0.0, 1.0)), |(least, most), limit| (least.min(limit), most.max(limit)));
    let air = ((most - least) * 0.25).max(10f64.powi(-(param.decimals as i32)) * 5.0);
    let (least, most) = (least - air, most + air);
    let step = 10f64.powi(-(param.decimals as i32));
    // Begins with the limit there is, or just beyond all values.
    let start = move |is_high: bool| {
        let limit = if is_high { high } else { low };
        let limit = if limit.is_nan() { if is_high { most - air } else { least + air } } else { limit };
        Trial { limit: limit.clamp(least, most), is_high }
    };
    if view.trial.get_untracked().is_none() {
        view.trial.set(Some(start(true)));
    }
    let now = move || view.trial.get().unwrap_or(start(true));
    let choose = move |e| {
        if let Ok(limit) = event_target_value(&e).parse::<f64>()
            && limit.is_finite()
        {
            view.trial.update(|own| *own = own.map(|own| Trial { limit, ..own }));
        }
    };
    let text = move |limit: f64| format!("{limit:.*}", param.decimals);
    let warns = move |trial: Trial| {
        ctx.read(Topic::Values, |ground| panels::would_warn(&ground.history, param, trial.limit, trial.is_high))
    };
    let result = move || {
        let times = match warns(now()) {
            0 => "would never have warned".to_string(),
            1 => "would have warned once".into(),
            n => format!("would have warned {n} times"),
        };
        let reach = ctx.read(Topic::Values, |ground| panels::reach(&ground.history));
        format!("{} {times} in the {reach} on record.", param.text(now().limit))
    };
    let real = move || {
        let limit = if now().is_high { high } else { low };
        match limit.is_nan() {
            true => "There is no such limit yet.".to_string(),
            false => format!(
                "The real one, {}: {}.",
                param.text(limit),
                match warns(Trial { limit, ..now() }) {
                    0 => "never".to_string(),
                    n => format!("{n}×"),
                }
            ),
        }
    };
    let side = move |is_high: bool| Signal::derive(move || now().is_high == is_high);
    let line = move || format!("warning {}={}", if now().is_high { "high" } else { "low" }, text(now().limit));
    view! {
        <Panel title="Try a limit" id="trial" help=HELP on_close=move || view.use_tool(Tool::None)>
            <div class="trial">
                <span class="seg" role="group" aria-label="Which limit">
                    <Choice is_on=side(true) on_choose=move || view.trial.set(Some(start(true)))>"High"</Choice>
                    <Choice is_on=side(false) on_choose=move || view.trial.set(Some(start(false)))>"Low"</Choice>
                </span>
                <input
                    type="range"
                    aria-label="Limit"
                    min=least
                    max=most
                    step=step
                    prop:value=move || text(now().limit)
                    on:input=choose
                />
                <input
                    type="number"
                    aria-label="Limit as a number"
                    step=step
                    prop:value=move || text(now().limit)
                    on:change=choose
                />
            </div>
            <p><b>{result}</b>" "{real}</p>
            <p class="muted">"For the mission file: "<code>{line}</code></p>
        </Panel>
    }
}
