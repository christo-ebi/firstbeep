use firstbeep_core::format;
use leptos::prelude::*;

use super::view::ChartView;
use crate::components::health_text_class;
use crate::state::{ChartLine, Topic, use_ctx};

const ROWS: u32 = 60;

/// The same data as rows, for screen readers and copying.
#[component]
pub fn ChartTable(lines: Memo<Vec<ChartLine>>, view: ChartView) -> impl IntoView {
    let ctx = use_ctx();
    let rows = move || {
        let window = view.window.get();
        let step = (window.span / f64::from(ROWS)).round().max(1.0);
        let lines = lines.get();
        ctx.read(Topic::Values, |ground| {
            let end = window.end.unwrap_or(ground.history.last_t()).floor();
            let times = (0..ROWS).map(|row| end - f64::from(row) * step);
            let shown = times.filter(|t| *t >= ground.history.first_t() && *t > end - window.span);
            let row = |t: f64| {
                let cell = |line: &ChartLine| {
                    let param = line.param;
                    let value = ground.history.known_at(param, t).unwrap_or(f64::NAN);
                    // A row stands for the time since the row below it. What it would hide is said.
                    let went = ground.history.range(param, t - step + 1.0, t).filter(|_| param.is_number());
                    let went = went.map(|(low, high)| (param.number(low), param.number(high)));
                    let went = went.filter(|(low, high)| step > 1.0 && low != high);
                    let went =
                        went.map(|(low, high)| view! { <small class="muted">{format!(" ({low} to {high})")}</small> });
                    let class = format!("num r {}", health_text_class(param.health_of(value)));
                    view! { <td class=class>{param.text(value)}{went}</td> }
                };
                let cells = lines.iter().map(cell).collect_view();
                view! { <tr><td class="num">{format::clock(t)}</td>{cells}</tr> }
            };
            shown.map(row).collect_view()
        })
    };
    let names = move || lines.get().into_iter().map(|l| view! { <th class="r">{l.param.name}</th> }).collect_view();
    view! {
        <div class="scroll chart-table" tabindex="0">
            <table class="grid">
                <thead><tr><th>"Time (UTC)"</th>{names}</tr></thead>
                <tbody>{rows}</tbody>
            </table>
        </div>
    }
}
