use firstbeep_cards::panels;
use leptos::prelude::*;

use super::Tool;
use super::panel::Panel;
use crate::charts::view::ChartView;
use crate::state::{ChartLine, Topic, use_ctx};

const HELP: &str = "Drag over the chart to set A and B. With the keyboard: move with the arrow keys, and press Enter for \
                    A and again for B. To zoom by dragging again, close this.";

/// What every line on the chart did between two marks.
#[component]
pub fn Measured(lines: Memo<Vec<ChartLine>>, view: ChartView) -> impl IntoView {
    let ctx = use_ctx();
    let has_several = move || lines.with(|lines| lines.len() > 1);
    let row = move |line: ChartLine| {
        let Some((a, b)) = view.measured.get() else { return ().into_any() };
        let facts = ctx.read(Topic::Values, |ground| panels::measured(&ground.history, line.param, a, b));
        let fact = |(name, value)| view! { <div><dt>{name}</dt><dd class="num">{value}</dd></div> };
        view! {
            <div class="measured">
                {has_several().then(|| view! { <b>{line.param.name}</b> })}
                <dl>{facts.into_iter().map(fact).collect_view()}</dl>
            </div>
        }
        .into_any()
    };
    view! {
        <Panel title="Measure" id="measure" help=HELP on_close=move || view.use_tool(Tool::None)>
            <Show
                when=move || view.measured.with(Option::is_some)
                fallback=|| view! { <p class="muted">"Drag over the chart to measure"</p> }
            >
                {move || lines.get().into_iter().map(row).collect_view()}
            </Show>
        </Panel>
    }
}
