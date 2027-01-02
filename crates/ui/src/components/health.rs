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
    let (low, high) = param.good_range();
    if low.is_none() && high.is_none() {
        return view! { <span class="faint">"No limits"</span> }.into_any();
    }
    // The ends of the bar are the alarm limits. Where there is none, it goes on a little
    // beyond the warning, or to zero if that is on the way.
    let width = low.zip(high).map_or_else(|| low.or(high).map_or(1.0, f64::abs).max(1e-9), |(low, high)| high - low);
    let is_zero_natural = low.is_none() && high.is_some_and(|high| high > 0.0);
    let start = match low {
        _ if !low_alarm.is_nan() => low_alarm,
        Some(low) => low - width * 0.25,
        None if is_zero_natural => 0.0,
        None => high.unwrap_or_default() - width,
    };
    let end = if high_alarm.is_nan() { high.unwrap_or(start + width) + width * 0.25 } else { high_alarm };
    let (normal, good_end) = (low.unwrap_or(start), high.unwrap_or(end));
    let percent = move |v: f64| ((v - start) / (end - start) * 100.0).clamp(0.0, 100.0);
    let between = |name: &str, low: f64, high: f64| match (low.is_nan(), high.is_nan()) {
        (true, true) => String::new(),
        (false, true) => format!("{name} below {}. ", param.text(low)),
        (true, false) => format!("{name} above {}. ", param.text(high)),
        (false, false) => format!("{name} below {} or above {}. ", param.number(low), param.text(high)),
    };
    let range = between("Warning", low_warning, high_warning) + between("Alarm", low_alarm, high_alarm).trim_end();
    let title = Signal::derive(move || format!("Now {}. {range}", param.text(value.get())));
    let pin = move || {
        let v = value.get();
        let class = format!("pin {}", health_class(param.health_of(v)));
        v.is_finite().then(|| view! { <i class=class style=format!("left:{:.1}%", percent(v))></i> })
    };
    let went = move || {
        reach.get().map(|(low, high)| {
            let (left, right) = (percent(low), percent(high));
            view! { <i class="went" style=format!("left:{left:.1}%;width:max({:.1}%, 2px)", right - left)></i> }
        })
    };
    let band = format!("left:{:.1}%;right:{:.1}%", percent(normal), 100.0 - percent(good_end));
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
