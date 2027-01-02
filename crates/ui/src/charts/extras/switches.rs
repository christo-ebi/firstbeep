use firstbeep_cards::{Window, panels};
use firstbeep_core::mission::{Param, Subsystem};
use leptos::prelude::*;

use super::panel::Panel;
use crate::cards::drawing;
use crate::charts::view::ChartView;
use crate::components::TickRow;
use crate::state::extras::Extra;
use crate::state::{Topic, storage, use_ctx};

const HELP: &str = "One strip for each mode or switch, on the time axis of the chart. Green is on or a special mode, \
                    grey is the usual state, pale grey means that nothing arrived. “Choose” adds those of other \
                    subsystems.";

/// Parameters chosen by hand. Without a choice, those of the subsystem on the chart.
fn chosen() -> Vec<Param> {
    storage::load_lines(&storage::per_standard("chart-switches")).iter().filter_map(|p| Param::by_path(p)).collect()
}

/// Modes and switches in the time that the chart shows.
#[component]
pub fn Switches(#[prop(into)] subsystems: Signal<Vec<Subsystem>>, view: ChartView) -> impl IntoView {
    const MOST: usize = 8;
    let ctx = use_ctx();
    let own = RwSignal::new(chosen());
    let is_choosing = RwSignal::new(false);
    let all = || Param::all().filter(|param| !param.is_number());
    let params = Memo::new(move |_| match own.get() {
        own if !own.is_empty() => own,
        _ => {
            let subsystems = subsystems.get();
            all().filter(|param| subsystems.contains(&param.app.subsystem)).take(MOST).collect()
        }
    });
    let second = ctx.memo(Topic::Values, |ground| ground.history.last_t() as i64);
    let strips = Memo::new(move |_| {
        let now = second.get() as f64 - 1.0;
        let (from, to) = view.window.get().edges(now);
        params.with(|params| ctx.peek(|ground| panels::switches(&ground.history, params, Window { from, to })))
    });
    let toggle = move |param: Param| {
        let mut list = params.get_untracked();
        match list.iter().position(|other| *other == param) {
            Some(at) => drop(list.drain(at..=at)),
            None if list.len() < MOST => list.push(param),
            None => return,
        }
        let text: Vec<String> = list.iter().map(|param| param.path()).collect();
        storage::save(&storage::per_standard("chart-switches"), &text.join("\n"));
        own.set(list);
    };
    let choice = move |param: Param| {
        let is_on = Signal::derive(move || params.with(|params| params.contains(&param)));
        view! {
            <TickRow is_on=is_on on_toggle=move || toggle(param)>
                <span class="grow">{param.name}<small class="mono">{param.app.subsystem.key}</small></span>
            </TickRow>
        }
    };
    let extras = ctx.settings.extras;
    let strip = |lane: firstbeep_cards::Lane| {
        view! { <div class="strip"><small>{lane.name}</small>{drawing(&lane.drawing)}</div> }
    };
    view! {
        <Panel
            title="Modes and switches"
            id="switches"
            help=HELP
            on_close=move || extras.update(|own| own.toggle(Extra::Switches))
        >
            <div class="strips" style=move || format!("--share:{:.4}", view.plot_share.get())>
                {move || strips.get().into_iter().map(strip).collect_view()}
            </div>
            <Show when=move || strips.with(Vec::is_empty)>
                <p class="muted">"This subsystem has no modes or switches"</p>
            </Show>
            <button
                type="button"
                class="link"
                aria-expanded=move || is_choosing.get().to_string()
                on:click=move |_| is_choosing.update(|is| *is = !*is)
            >
                {move || if is_choosing.get() { "Done" } else { "Choose" }}
            </button>
            <Show when=move || is_choosing.get()>
                <div class="switch-choices">{all().map(choice).collect_view()}</div>
            </Show>
        </Panel>
    }
}
