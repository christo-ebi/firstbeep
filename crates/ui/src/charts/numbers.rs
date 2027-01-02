use firstbeep_core::mission::Param;
use leptos::prelude::*;

use super::view::ChartView;
use crate::state::{Topic, use_ctx};

/// Lowest, average and highest value in view, and the limits.
#[component]
pub fn Numbers(param: Param, view: ChartView) -> impl IntoView {
    let ctx = use_ctx();
    let rows = move || {
        let window = view.window.get();
        ctx.read(Topic::Values, |ground| {
            let (from, to) = window.edges(ground.history.last_t());
            summary(
                param,
                ground.history.between(param, from, to),
                ground.history.range(param, from, to),
                ground.history.usual_step(param),
            )
        })
    };
    let row = |(name, value): (&'static str, String)| view! { <div><dt>{name}</dt><dd class="num">{value}</dd></div> };
    view! { <dl class="stats">{move || rows().into_iter().map(row).collect_view()}</dl> }
}

fn summary(param: Param, values: &[f64], went: Option<(f64, f64)>, step: Option<f64>) -> [(&'static str, String); 6] {
    let known: Vec<f64> = values.iter().filter(|v| !v.is_nan()).copied().collect();
    let text = |v: Option<f64>| v.filter(|_| param.is_number()).map_or("—".into(), |v| param.text(v));
    let average = (!known.is_empty()).then(|| known.iter().sum::<f64>() / known.len() as f64);
    // Measured against how often one is due. For one that is only sent when it changes,
    // nobody can say how many there should have been.
    let due = step.map(|step| (values.len() as f64 / step.max(1.0)).max(1.0));
    let received = due.map_or("—".into(), |due| format!("{:.1}%", (known.len() as f64 / due * 100.0).min(100.0)));
    let [low_alarm, low_warning, high_warning, high_alarm] = param.limits;
    [
        ("Low", text(went.map(|(low, _)| low))),
        ("Average", text(average)),
        ("High", text(went.map(|(_, high)| high))),
        ("Normal range", limits(param, low_warning, high_warning)),
        ("Alarm range", limits(param, low_alarm, high_alarm)),
        ("Samples received", received),
    ]
}

fn limits(param: Param, low: f64, high: f64) -> String {
    match (low.is_nan(), high.is_nan()) {
        (true, true) => "Not set".into(),
        (true, false) => format!("Below {}", param.text(high)),
        (false, true) => format!("Above {}", param.text(low)),
        (false, false) => format!("{} to {}", param.number(low), param.text(high)),
    }
}
