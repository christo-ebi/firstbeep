//! The chosen parameters at a glance.

use firstbeep_core::ground::Ground;
use firstbeep_core::mission::{Health, Kind, Param, Subsystem};
use leptos::prelude::*;

use super::grid::Tiles;
use crate::cards::CardHelp;
use crate::components::{health_class, icon, param_href, subsystem_href};
use crate::folder::in_folder;
use crate::state::{Topic, use_ctx};

/// One tile per parameter, coloured by health and by the margin to its limits.
#[component]
pub fn HealthMap(tiles: Memo<Tiles>) -> impl IntoView {
    let ctx = use_ctx();
    // A subsystem that is not shown appears while something in it is out of limits.
    let urgent = ctx.memo(Topic::Values, move |ground| {
        let is_urgent = |subsystem: &Subsystem| subsystem.params().any(|param| is_out_of_limits(ground, param));
        Subsystem::all().filter(is_urgent).collect::<Vec<_>>()
    });
    let subsystems = move || {
        let chosen: Vec<Subsystem> = tiles.with(|tiles| tiles.iter().map(|(subsystem, _)| *subsystem).collect());
        let more: Vec<Subsystem> = urgent.get().into_iter().filter(|subsystem| !chosen.contains(subsystem)).collect();
        [chosen, more].concat()
    };
    let group = move |subsystem| view! { <Group subsystem=subsystem tiles=tiles/> };
    view! {
        <div class="map" role="group" aria-label="Health map">
            <For each=subsystems key=|subsystem| *subsystem children=group/>
            <p class="legend">
                <span class="ramp">
                    <i class="sw m0"></i><i class="sw m1"></i><i class="sw m2"></i>
                    "Nominal, from most to least margin"
                </span>
                <span><i class="sw m-none"></i>"No limits set"</span>
                <span><i class="sw warn"></i>"Warning"</span>
                <span><i class="sw alarm"></i>"Alarm"</span>
                <span><i class="sw stale"></i>"Stale"</span>
                <CardHelp kind=Kind::Tiles id="help-tiles"/>
            </p>
        </div>
    }
}

fn is_out_of_limits(ground: &Ground, param: Param) -> bool {
    matches!(ground.health.of(param), Health::Warning | Health::Alarm)
}

/// The chosen parameters of a subsystem, and those that are out of limits, whether
/// they were chosen or not.
#[component]
fn Group(subsystem: Subsystem, tiles: Memo<Tiles>) -> impl IntoView {
    let ctx = use_ctx();
    let urgent = ctx.memo(Topic::Values, move |ground| {
        subsystem.params().filter(|param| is_out_of_limits(ground, *param)).collect::<Vec<_>>()
    });
    let params = move || {
        let of = |tiles: &Tiles| tiles.iter().find(|(own, _)| *own == subsystem).map(|(_, params)| params.clone());
        let chosen = tiles.with(of).unwrap_or_default();
        let more: Vec<Param> = urgent.get().into_iter().filter(|param| !chosen.contains(param)).collect();
        [chosen, more].concat()
    };
    view! {
        <div class="map-group">
            <a href=in_folder(&subsystem_href(subsystem)) class="map-title">
                <b>{subsystem.name}</b><span>{subsystem.origin.label()}</span>
            </a>
            <div class="tiles">
                <For each=params key=|param| *param children=|param| view! { <Tile param=param/> }/>
            </div>
        </div>
    }
}

/// Shade of a nominal value, by how close it is to a limit.
fn margin_class(param: Param, value: f64) -> &'static str {
    match param.closeness(value) {
        None => "m-none",
        Some(c) if c < 0.45 => "m0",
        Some(c) if c < 0.75 => "m1",
        Some(_) => "m2",
    }
}

#[component]
fn Tile(param: Param) -> impl IntoView {
    let ctx = use_ctx();
    let value = ctx.last_value(param);
    let health = ctx.memo(Topic::Values, move |ground| ground.health.of(param));
    let class = move || {
        let margin = if health.get() == Health::Nominal { margin_class(param, value.get()) } else { "" };
        format!("tile {} {margin}", health_class(health.get()))
    };
    let sign = move || {
        let is_bad = matches!(health.get(), Health::Warning | Health::Alarm);
        is_bad.then(|| icon(health_class(health.get())))
    };
    view! {
        <a
            href=in_folder(&param_href(param))
            class=class
            title=move || format!("{}: {}", param.name, health.get().label())
        >
            <span>{param.name}</span><b>{move || param.text(value.get())}</b>{sign}
        </a>
    }
}
