use crate::folder::in_folder;
use firstbeep_core::format;
use firstbeep_core::mission::{Param, Subsystem};
use leptos::prelude::*;
use leptos_router::NavigateOptions;
use leptos_router::hooks::use_navigate;

pub fn subsystem_href(subsystem: Subsystem) -> String {
    format!("/subsystem/{}", subsystem.key)
}

/// Address of a parameter's chart.
pub fn param_href(param: Param) -> String {
    format!("{}?p={}", subsystem_href(param.app.subsystem), param.id)
}

/// Address of a parameter's chart at one moment.
pub fn param_at(param: Param, t: f64) -> String {
    format!("{}&t={t:.0}", param_href(param))
}

/// A time that opens the chart around that moment, if there is one to show.
#[component]
pub fn EventTime(t: f64, param: Option<Param>) -> impl IntoView {
    match param {
        Some(param) => view! { <TimeLink t=t param=param/> }.into_any(),
        None => view! { <span class="num">{format::clock(t)}</span> }.into_any(),
    }
}

/// A time that opens the chart around that moment.
#[component]
pub fn TimeLink(t: f64, param: Param) -> impl IntoView {
    let title = format!("Show {} at this moment", param.name);
    view! { <a href=in_folder(&param_at(param, t)) class="time-link num" title=title>{format::clock(t)}</a> }
}

/// Opens a parameter's chart. The flag replaces the page in the history instead
/// of adding one.
pub fn go_to_param() -> Callback<(Param, bool)> {
    let navigate = StoredValue::new_local(use_navigate());
    Callback::new(move |(param, replace): (Param, bool)| {
        let options = NavigateOptions { replace, scroll: !replace, ..Default::default() };
        navigate.with_value(|go| go(&param_href(param), options));
    })
}
