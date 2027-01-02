use firstbeep_core::mission::{Health, Param};
use leptos::prelude::*;

use super::{Help, icon};

/// Name of a state in the stylesheet, and of its icon.
pub fn health_class(health: Health) -> &'static str {
    match health {
        Health::Nominal => "ok",
        Health::Stale => "stale",
        Health::Warning => "warn",
        Health::Alarm => "alarm",
    }
}

/// Class for a number that is only coloured when something is wrong.
pub fn health_text_class(health: Health) -> &'static str {
    match health {
        Health::Nominal => "",
        Health::Stale => "stale-text",
        Health::Warning => "warn-text",
        Health::Alarm => "alarm-text",
    }
}

/// Coloured icon with a text label, so that a state never depends on colour
/// alone.
#[component]
pub fn HealthChip(#[prop(into)] health: Signal<Health>) -> impl IntoView {
    view! {
        <span class=move || format!("chip {}", health_class(health.get()))>
            {move || icon(health_class(health.get()))} {move || health.get().label()}
        </span>
    }
}

/// Where a value sits between its limits.
#[component]
pub fn LimitBar(
    param: Param,
    #[prop(into)] value: Signal<f64>,
    /// How far the value went, if that is shown.
    #[prop(into, default = Signal::from(None))]
    reach: Signal<Option<(f64, f64)>>,
) -> impl IntoView {
    let [low_alarm, low_warning, high_warning, high_alarm] = param.limits;
    if low_warning.is_nan() && high_warning.is_nan() {
        return view! { <span class="faint">"No limits"</span> }.into_any();
    }
    let has_low = !low_warning.is_nan();
    let start = if low_alarm.is_nan() { 0.0 } else { low_alarm };
    let normal = if has_low { low_warning } else { start };
    let percent = move |v: f64| ((v - start) / (high_alarm - start) * 100.0).clamp(0.0, 100.0);
    let range = if has_low {
        format!(
            "Normal {} to {}. Alarm below {} or above {}.",
            param.number(normal),
            param.text(high_warning),
            param.number(start),
            param.text(high_alarm)
        )
    } else {
        format!("Normal below {}. Alarm above {}.", param.text(high_warning), param.text(high_alarm))
    };
    let title = Signal::derive(move || format!("Now {}. {range}", param.text(value.get())));
    let pin = move || {
        let v = value.get();
        let class = format!("pin {}", health_class(param.health_of(v)));
        (!v.is_nan()).then(|| view! { <i class=class style=format!("left:{:.1}%", percent(v))></i> })
    };
    let went = move || {
        reach.get().map(|(low, high)| {
            let (left, right) = (percent(low), percent(high));
            view! { <i class="went" style=format!("left:{left:.1}%;width:max({:.1}%, 2px)", right - left)></i> }
        })
    };
    let band = format!("left:{:.1}%;right:{:.1}%", percent(normal), 100.0 - percent(high_warning));
    view! {
        <span class="limits" title=title role="img" aria-label=title>
            <i class="band" style=band></i>
            {went}
            {pin}
        </span>
    }
    .into_any()
}

/// Labelled example that explains the limit bars.
#[component]
pub fn LimitHelp() -> impl IntoView {
    view! {
        <Help id="help-limits" title="How to read the limit bar">
            <div class="limit-demo">
                <span class="limits">
                    <i class="band" style="left:20%;right:20%"></i>
                    <i class="pin ok" style="left:58%"></i>
                </span>
                <div class="limit-marks num">
                    <i style="left:0">"Low alarm"</i>
                    <i style="left:20%">"Low warning"</i>
                    <i style="left:80%">"High warning"</i>
                    <i style="left:100%">"High alarm"</i>
                </div>
            </div>
            <dl class="help-list">
                <div>
                    <dt><i class="pin ok still"></i></dt>
                    <dd><b>"Dot. "</b>"The value right now. It turns amber or red when it leaves the normal range."</dd>
                </div>
                <div>
                    <dt><i class="demo-band"></i></dt>
                    <dd><b>"Grey middle. "</b>"The normal range."</dd>
                </div>
                <div>
                    <dt><i class="demo-ends"></i></dt>
                    <dd><b>"Amber ends. "</b>"The warning zone. The very ends are the alarm limits."</dd>
                </div>
            </dl>
            <p>
                "The closer the dot is to an end, the less margin is left. Point at a bar to see its numbers. \
                “No limits” means none are set for that parameter."
            </p>
        </Help>
    }
}
