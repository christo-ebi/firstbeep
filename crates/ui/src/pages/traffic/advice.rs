use firstbeep_core::traffic::{Finding, findings, rate_text};
use leptos::prelude::*;

use super::Filters;
use crate::state::{Topic, use_ctx};

const SHOWN: usize = 6;

/// Messages that are worth a look, the largest saving first.
#[component]
pub fn Advice(filters: Filters) -> impl IntoView {
    let shows_all = RwSignal::new(false);
    let found = use_ctx()
        .memo(Topic::Values, |ground| findings(&ground.traffic, &ground.report_periods, ground.history.last_t()));
    let row = move |finding: Finding| {
        let select = move |_| {
            if let Some(stream) = finding.stream {
                filters.direction.set(stream.direction());
                filters.selected.set(Some(stream));
            }
        };
        let saving = (finding.saving > 0.0).then(|| view! { <b class="num">{rate_text(finding.saving)}</b> });
        view! {
            <li>
                <button type="button" class="finding" on:click=select>
                    <span class="row"><b>{finding.about}</b>{saving}</span><small>{finding.text}</small>
                </button>
            </li>
        }
    };
    let rows = move || {
        let count = if shows_all.get() { usize::MAX } else { SHOWN };
        found.get().into_iter().take(count).map(row).collect_view()
    };
    let more = move || found.with(Vec::len).saturating_sub(SHOWN);
    let more_label = move || if shows_all.get() { "Show fewer".to_string() } else { format!("Show {} more", more()) };
    view! {
        <section class="card flush advice">
            <header class="card-head">
                <h2>"Worth a look"</h2><small class="faint">"Telemetry, last hour. Savings cannot be added up."</small>
            </header>
            <ul>{rows}</ul>
            <Show when=move || found.with(Vec::is_empty)><p class="empty">"Nothing stands out."</p></Show>
            <Show when=move || more() != 0>
                <p class="empty">
                    <button type="button" class="link" on:click=move |_| shows_all.update(|s| *s = !*s)>
                        {more_label}
                    </button>
                </p>
            </Show>
        </section>
    }
}
