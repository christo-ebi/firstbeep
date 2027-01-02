use firstbeep_core::mission::{Param, Subsystem};
use leptos::prelude::*;

use super::extras::MoreMenu;
use super::go_to_time::GoToTime;
use super::marks_menu::MarksMenu;
use super::picker::ComparePicker;
use super::view::ChartView;
use crate::components::{Choice, icon};
use crate::state::ChartLine;

const RANGES: [(f64, &str); 5] = [(60.0, "1m"), (300.0, "5m"), (900.0, "15m"), (1800.0, "30m"), (3600.0, "1H")];

#[component]
pub fn Toolbar(
    view: ChartView,
    #[prop(into)] subsystems: Signal<Vec<Subsystem>>,
    lead: Signal<Option<Param>>,
    extras: RwSignal<Vec<ChartLine>>,
    shows_table: RwSignal<bool>,
    is_full_screen: RwSignal<bool>,
    /// One line only.
    is_single: Signal<bool>,
) -> impl IntoView {
    let is_live = Memo::new(move |_| view.is_live());
    let range = move |(seconds, label): (f64, &'static str)| {
        let is_on = Signal::derive(move || view.window.with(|w| (w.span - seconds).abs() < 0.5));
        view! { <Choice is_on=is_on on_choose=move || view.show_live(seconds)>{label}</Choice> }
    };
    let shows_line = move |smooth: bool| Signal::derive(move || !shows_table.get() && view.is_smooth.get() == smooth);
    let show_line = move |smooth: bool| {
        move || {
            view.is_smooth.set(smooth);
            shows_table.set(false);
        }
    };
    let play = move || if is_live.get() { "Pause" } else { "Go live" };
    let play_label = move || {
        if is_live.get() { icon("pause").into_any() } else { view! { {icon("play")}<span>"Live"</span> }.into_any() }
    };
    let full = move || if is_full_screen.get() { "Exit full screen" } else { "Full screen" };
    let has_lead = Memo::new(move |_| lead.get().is_some());
    view! {
        <div class="toolbar">
            <div class="seg ranges" role="group" aria-label="Time range">
                {RANGES.into_iter().map(range).collect_view()}
            </div>
            <div class="seg" role="group" aria-label="Zoom">
                <button type="button" aria-label="Zoom out" title="Zoom out (−)" on:click=move |_| view.zoom_step(2.0)>
                    {icon("minus")}
                </button>
                <button type="button" aria-label="Zoom in" title="Zoom in (+)" on:click=move |_| view.zoom_step(0.5)>
                    {icon("plus")}
                </button>
                <button
                    type="button"
                    aria-label="Earlier"
                    title="Earlier (Shift + left arrow)"
                    on:click=move |_| view.shift(-0.5)
                >
                    {icon("back")}
                </button>
                <button
                    type="button"
                    aria-label="Later"
                    title="Later (Shift + right arrow)"
                    disabled=is_live
                    on:click=move |_| view.shift(0.5)
                >
                    {icon("forward")}
                </button>
            </div>
            <div class="seg" role="group" aria-label="Line style">
                <Choice
                    is_on=shows_line(true)
                    on_choose=show_line(true)
                    title="Smooth line, with the true low and high shaded behind it"
                >
                    "Smooth"
                </Choice>
                <Choice
                    is_on=shows_line(false)
                    on_choose=show_line(false)
                    title="Every sample, joined by straight lines"
                >
                    "Raw"
                </Choice>
                <Choice is_on=shows_table on_choose=move || shows_table.set(true) title="Values as a table">
                    "Table"
                </Choice>
            </div>
            <MarksMenu subsystems=subsystems view=view/>
            <Show
                when=move || has_lead.get()
                fallback=move || view! { <GoToTime subsystems=subsystems on_go=Callback::new(move |t| view.jump_to(t)) is_link=false/> }
            >
                <ComparePicker lines=extras lead=lead is_wide=false/>
            </Show>
            <MoreMenu view=view is_single=is_single/>
            <button
                type="button"
                class="btn icon-only"
                aria-label=play
                title=play
                on:click=move |_| view.toggle_live()
            >
                {play_label}
            </button>
            <button
                type="button"
                class="btn icon-only"
                aria-label=full
                title="Full screen"
                on:click=move |_| is_full_screen.update(|f| *f = !*f)
            >
                {move || icon(if is_full_screen.get() { "close" } else { "expand" })}
            </button>
        </div>
    }
}
