use firstbeep_cards::panels;
use firstbeep_core::mission::Param;
use leptos::prelude::*;

use super::Tool;
use super::panel::Panel;
use crate::cards::drawing;
use crate::charts::view::ChartView;
use crate::state::{Topic, use_ctx};

const HELP: &str = "A high bar means that the value swings in this rhythm: slow ones on the left, fast ones on the \
                    right. Only rhythms can be seen that take longer than two \
                    reports, and that go round at least three times in view. At most the last 17 \
                    minutes in view are used.";

/// The rhythms in the part of the line that is in view.
#[component]
pub fn Frequency(param: Param, view: ChartView) -> impl IntoView {
    let ctx = use_ctx();
    // Once a second is enough, and costs little.
    let second = ctx.memo(Topic::Values, |ground| ground.history.last_t() as i64);
    let found = Memo::new(move |_| {
        let now = second.get() as f64 - 1.0;
        let (from, to) = view.window.get().edges(now);
        ctx.peek(|ground| panels::frequencies(ground, param, from, to.min(now)))
    });
    view! {
        <Panel title="Frequency" id="frequency" help=HELP on_close=move || view.use_tool(Tool::None)>
            {move || match found.get() {
                Some((picture, words)) => view! { <p><b>{words}</b></p>{drawing(&picture)} }.into_any(),
                None => view! { <p class="muted">"Not enough values in view"</p> }.into_any(),
            }}
        </Panel>
    }
}
