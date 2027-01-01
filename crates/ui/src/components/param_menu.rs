use firstbeep_core::mission::messages::address;
use firstbeep_core::mission::{Health, Param};
use leptos::html::Div;
use leptos::prelude::*;
use wasm_bindgen::JsCast;
use web_sys::HtmlElement;

use super::{health_text_class, icon, place_popover};
use crate::state::{Topic, use_ctx};

/// Drop-down for one of the parameters of a subsystem, with live values. Arrow keys,
/// Home, End and typing a letter work as in a native list.
#[component]
pub fn ParamMenu(value: Param, on_choose: Callback<Param>) -> impl IntoView {
    let popover = NodeRef::<Div>::new();
    let subsystem = value.app.subsystem;
    // Grouped by app, with a heading where the subsystem has several.
    let params: Vec<Param> = subsystem.apps().flat_map(|app| app.params()).collect();
    let first_of_app: Vec<Param> = subsystem.apps().filter_map(|app| app.params().next()).collect();
    let selected = params.iter().position(|p| *p == value).unwrap_or(0);
    let list = StoredValue::new(params.clone());

    let focus = move |row: usize| {
        let rows = popover.get_untracked().and_then(|p| p.query_selector_all("[role=option]").ok());
        if let Some(row) = rows.and_then(|r| r.get(row as u32)).and_then(|r| r.dyn_into::<HtmlElement>().ok()) {
            let _ = row.focus();
        }
    };
    let open = move |e: leptos::ev::MouseEvent| {
        place_popover(&e, &popover);
        // It becomes visible, and can take the focus, one frame after it is placed.
        request_animation_frame(move || request_animation_frame(move || focus(selected)));
    };
    let open_with_arrow = move |e: leptos::ev::KeyboardEvent| {
        if e.key() == "ArrowDown" {
            e.prevent_default();
            if let Some(button) = e.current_target().and_then(|t| t.dyn_into::<HtmlElement>().ok()) {
                button.click();
            }
        }
    };
    let move_focus = move |e: leptos::ev::KeyboardEvent| {
        let focused = document().active_element().and_then(|a| a.get_attribute("data-i"));
        let now = focused.and_then(|i| i.parse().ok()).unwrap_or(selected);
        if let Some(row) = list.with_value(|params| row_for_key(&e.key(), now, params)) {
            e.prevent_default();
            e.stop_propagation();
            focus(row);
        }
    };
    let has_headings = subsystem.has_several_apps();
    let row = |(i, param): (usize, Param)| {
        let heading = (has_headings && first_of_app.contains(&param)).then(|| {
            view! {
                <p class="app-head" role="presentation">
                    {param.app.name}<small class="mono">{address(param.app)}</small>
                </p>
            }
        });
        view! { {heading}<MenuRow param=param row=i is_selected=param == value on_choose=on_choose/> }
    };
    view! {
        <button
            type="button"
            class="menu-btn"
            popovertarget="param-menu"
            aria-haspopup="listbox"
            aria-label=format!("Parameter: {}", value.name)
            on:click=open
            on:keydown=open_with_arrow
        >
            {value.name}{icon("down")}
        </button>
        <div
            node_ref=popover
            id="param-menu"
            popover="auto"
            class="pop param-menu"
            role="listbox"
            aria-label="Parameter"
            on:keydown=move_focus
        >
            {params.into_iter().enumerate().map(row).collect_view()}
        </div>
    }
}

#[component]
fn MenuRow(param: Param, row: usize, is_selected: bool, on_choose: Callback<Param>) -> impl IntoView {
    let ctx = use_ctx();
    let value = ctx.last_value(param);
    let health = ctx.memo(Topic::Values, move |ground| ground.health.of(param));
    let class = move || match health.get() {
        Health::Nominal => "num muted".to_string(),
        other => format!("num {}", health_text_class(other)),
    };
    let choose = move |_| {
        if !is_selected {
            on_choose.run(param);
        }
    };
    view! {
        <button
            type="button"
            role="option"
            data-i=row
            aria-selected=is_selected.to_string()
            popovertarget="param-menu"
            popovertargetaction="hide"
            on:click=choose
        >
            <i class="tick">{is_selected.then(|| icon("ok"))}</i>
            <span class="grow">{param.name}</span>
            <span class=class>{move || param.text(value.get())}</span>
        </button>
    }
}

/// The row a key moves to. None for keys that do nothing here.
fn row_for_key(key: &str, now: usize, params: &[Param]) -> Option<usize> {
    let count = params.len();
    match key {
        "ArrowDown" => (now + 1).checked_rem(count),
        "ArrowUp" => (now + count).checked_sub(1)?.checked_rem(count),
        "Home" => Some(0),
        "End" => count.checked_sub(1),
        // The next parameter that starts with this letter.
        letter if letter.chars().count() == 1 && letter != " " => {
            let after = params.iter().enumerate().cycle().skip(now + 1).take(count);
            let mut after = after.filter(|(_, p)| p.name.to_lowercase().starts_with(&letter.to_lowercase()));
            after.next().map(|(row, _)| row)
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use firstbeep_core::mission::demo::subsystems;

    use super::*;

    #[test]
    fn keys_move_like_in_a_native_list() {
        let params: Vec<Param> = subsystems::EPS.apps().flat_map(|a| a.params()).collect();
        let last = params.len() - 1;
        assert_eq!(row_for_key("ArrowDown", last, &params), Some(0));
        assert_eq!(row_for_key("ArrowUp", 0, &params), Some(last));
        let row = row_for_key("p", 0, &params).unwrap();
        assert!(params[row].name.starts_with('P'));
        assert_eq!((row_for_key("é", 0, &params), row_for_key("Tab", 0, &params)), (None, None));
    }
}
