use std::time::Duration;

use leptos::prelude::*;
use leptos_router::NavigateOptions;
use leptos_router::hooks::{use_navigate, use_query_map};

use crate::browser;
use crate::charts::{ChartCard, ComparePicker};
use crate::components::{PageHead, icon};
use crate::state::{series, use_ctx};

/// Title, explanation and parameters of comparisons to start from.
const SUGGESTIONS: [(&str, &str, &str); 3] = [
    (
        "Heater test",
        "Battery, heater, bus current and the bay around them",
        "EPS.BAT_TEMP,EPS.HEATER,EPS.BUS_I,THM.TANK_T",
    ),
    (
        "Every temperature",
        "Six sensors from four subsystems on one scale",
        "EPS.BAT_TEMP,OBC.CORE_T,COM.PA_T,THM.OBC_T,THM.PANEL_T,THM.RF_T",
    ),
    ("Radio and power", "Does transmitting disturb the bus?", "COM.TX_PWR,COM.PA_T,EPS.BUS_V,EPS.BUS_I"),
];

/// Several parameters of any subsystem on one time axis.
#[component]
pub fn ComparePage() -> impl IntoView {
    let compare = use_ctx().compare;
    follow_address();
    let is_empty = Memo::new(move |_| compare.with(Vec::is_empty));
    let nothing = || {
        view! {
            <div class="card blank">
                {icon("compare")}
                <h2>"Nothing to compare yet"</h2>
                <p class="muted">"Add parameters one by one, or start from a suggestion below."</p>
            </div>
        }
    };
    let suggestion = |(title, detail, params): (&'static str, &'static str, &'static str)| {
        let choose = move |_| {
            compare.set(series::from_text(params));
            window().scroll_to_with_x_and_y(0.0, 0.0);
        };
        view! {
            <button type="button" class="card idea" on:click=choose>
                <b>{title}</b><span class="muted">{detail}</span>
            </button>
        }
    };
    view! {
        <div class="page">
            <div class="row">
                <PageHead
                    title="Compare"
                    text="Up to six parameters from any subsystem on one time axis. Copy the address to share the view \
                          and the moment."
                />
                <Show when=move || !is_empty.get()>
                    <button type="button" class="btn" on:click=move |_| compare.set(vec![])>"Clear"</button>
                </Show>
            </div>
            <Show when=move || !is_empty.get() fallback=nothing><ChartCard lead=None extras=compare/></Show>
            <div class="center"><ComparePicker lines=compare lead=None is_wide=true/></div>
            <h2>"Suggestions"</h2>
            <div class="cards">{SUGGESTIONS.map(suggestion).into_iter().collect_view()}</div>
        </div>
    }
}

/// Reads the parameters from the address, and keeps the address in step, so
/// that it can be copied to a colleague.
fn follow_address() {
    let compare = use_ctx().compare;
    let navigate = StoredValue::new_local(use_navigate());
    let query = use_query_map();
    let in_address = move || query.with_untracked(|q| q.get("p")).unwrap_or_default();
    // A shared link wins over what was open last.
    let shared = series::from_text(&in_address());
    if !shared.is_empty() {
        compare.set(shared);
    }
    Effect::new(move |_| {
        let wanted = compare.with(|lines| series::to_text(lines));
        if in_address() == wanted {
            return;
        }
        let update = move || {
            let is_old = compare.with_untracked(|lines| series::to_text(lines)) != wanted;
            if browser::address().0 != "/compare" || is_old {
                return;
            }
            let moment = query.try_with_untracked(|q| q.get("t")).flatten();
            let moment = moment.map(|t| format!("&t={t}")).unwrap_or_default();
            let address = if wanted.is_empty() { "/compare".into() } else { format!("/compare?p={wanted}{moment}") };
            let options = NavigateOptions { replace: true, scroll: false, ..Default::default() };
            navigate.try_with_value(|go| go(&address, options));
        };
        // Wait until the browser has recorded this page. Replacing earlier would
        // overwrite the page the user came from.
        set_timeout(update, Duration::from_millis(150));
    });
}
