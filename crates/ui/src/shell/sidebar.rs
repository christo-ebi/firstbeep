use std::time::Duration;

use firstbeep_core::mission::Subsystem;
use leptos::prelude::*;

use super::{APP_NAME, PAGES, Page};
use crate::components::{health_class, icon, subsystem_href};
use crate::folder::{in_folder, use_path};
use crate::state::{Topic, use_ctx};

/// Delays keep the sidebar still when the pointer only passes by, or slips off
/// for a moment.
const OPEN_AFTER: Duration = Duration::from_millis(110);
const CLOSE_AFTER: Duration = Duration::from_millis(260);

/// Pages in the bar at the foot of narrow screens.
const BOTTOM_PAGES: usize = 5;

pub fn logo() -> impl IntoView {
    // Horizon line with a pass arc over it.
    view! {
        <svg class="logo" viewBox="0 0 24 24" aria-hidden="true">
            <path d="M3 17.500h18"/>
            <path d="M5 17.500a7 7 0 0 1 14 0" opacity=".45"/>
            <circle cx="17" cy="9" r="2.200"/>
        </svg>
    }
}

fn current(is_current: bool) -> &'static str {
    if is_current { "page" } else { "false" }
}

#[component]
pub fn Sidebar() -> impl IntoView {
    let ctx = use_ctx();
    let settings = ctx.settings;
    let path = use_path();
    Effect::new(move |_| {
        path.track();
        ctx.shows_drawer.set(false);
    });
    let is_peeking = RwSignal::new(false);
    let request = StoredValue::new(0u32);
    let peek = move |open: bool| {
        request.update_value(|r| *r = r.wrapping_add(1));
        let mine = request.get_value();
        let apply = move || {
            if request.try_get_value() == Some(mine) {
                is_peeking.set(open);
            }
        };
        set_timeout(apply, if open { OPEN_AFTER } else { CLOSE_AFTER });
    };
    let focus_in = move |e: leptos::ev::FocusEvent| {
        // Only for the keyboard. A click must not open it.
        if event_target::<web_sys::Element>(&e).matches(":focus-visible").unwrap_or(false) {
            peek(true);
        }
    };
    let is_open = move || settings.keeps_sidebar.get() || settings.is_narrow.get() || is_peeking.get();
    let floats = move || is_peeking.get() && !settings.keeps_sidebar.get() && !settings.is_narrow.get();
    let page_link = move |page: Page| {
        view! {
            <a
                href=in_folder(page.address)
                class="nav"
                title=page.title
                aria-current=move || current(path.get() == page.address)
            >
                {icon(page.symbol)}<span>{page.title}</span>
            </a>
        }
    };
    let bottom_link = move |page: Page| {
        view! {
            <a href=in_folder(page.address) aria-current=move || current(path.get() == page.address)>
                {icon(page.symbol)}<span>{page.title}</span>
            </a>
        }
    };
    let open_settings = move |_| {
        ctx.shows_drawer.set(false);
        ctx.shows_settings.set(true);
    };
    view! {
        <Show when=move || ctx.shows_drawer.get()>
            <div class="scrim drawer-scrim" on:click=move |_| ctx.shows_drawer.set(false)></div>
        </Show>
        <aside
            class="sidebar"
            class:open=is_open
            class:float=floats
            class:drawer=move || ctx.shows_drawer.get()
            on:pointerenter=move |e| if e.pointer_type() == "mouse" { peek(true) }
            on:pointerleave=move |e| if e.pointer_type() == "mouse" { peek(false) }
            on:focusin=focus_in
            on:focusout=move |_| peek(false)
            on:keydown=move |e| if e.key() == "Escape" { peek(false) }
        >
            <Brand/>
            <nav aria-label="Main">
                {PAGES.map(page_link).into_iter().collect_view()}
            </nav>
            <p class="nav-label">"Subsystems"</p>
            <nav aria-label="Subsystems">
                {Subsystem::all().map(|subsystem| view! { <SubsystemLink subsystem=subsystem/> }).collect_view()}
            </nav>
            <button type="button" class="nav foot" title="Settings" on:click=open_settings>
                {icon("settings")}<span>"Settings"</span>
            </button>
        </aside>
        <nav class="bottom" aria-label="Main">
            {PAGES.into_iter().take(BOTTOM_PAGES).map(bottom_link).collect_view()}
            <button
                type="button"
                aria-label="More: subsystems, packets, tests and settings"
                on:click=move |_| ctx.shows_drawer.update(|d| *d = !*d)
            >
                {icon("more")}<span>"More"</span>
            </button>
        </nav>
    }
}

/// Logo, and the button that keeps the sidebar open or closes the menu.
#[component]
fn Brand() -> impl IntoView {
    let ctx = use_ctx();
    let (is_narrow, is_kept) = (ctx.settings.is_narrow, ctx.settings.keeps_sidebar);
    let label = move || match (is_narrow.get(), is_kept.get()) {
        (true, _) => "Close menu",
        (_, true) => "Close sidebar automatically",
        _ => "Keep sidebar open",
    };
    let symbol = move || match (is_narrow.get(), is_kept.get()) {
        (true, _) => "close",
        (_, true) => "sidebar",
        _ => "pin",
    };
    let press = move |_| {
        if is_narrow.get_untracked() {
            ctx.shows_drawer.set(false);
        } else {
            is_kept.update(|k| *k = !*k);
        }
    };
    view! {
        <div class="brand">
            <a href=in_folder("/") class="wordmark" aria-label=APP_NAME>{logo()}<span>{APP_NAME}</span></a>
            <button
                type="button"
                class="icon-btn"
                aria-label=label
                title=move || format!("{} (Ctrl B)", label())
                aria-pressed=move || is_kept.get().to_string()
                on:click=press
            >
                {move || icon(symbol())}
            </button>
        </div>
    }
}

#[component]
fn SubsystemLink(subsystem: Subsystem) -> impl IntoView {
    let health = use_ctx().memo(Topic::Values, move |ground| ground.subsystem_health(subsystem));
    let path = use_path();
    view! {
        <a
            href=in_folder(&subsystem_href(subsystem))
            class="nav subsystem"
            title=move || format!("{}: {}", subsystem.name, health.get().label())
            aria-current=move || current(path.get() == subsystem_href(subsystem))
        >
            <b class="mono">{subsystem.key}</b>
            <span>{subsystem.name}</span>
            <i class=move || format!("pip {}", health_class(health.get()))></i>
        </a>
    }
}
