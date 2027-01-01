use leptos::ev::KeyboardEvent;
use leptos::prelude::*;
use leptos_router::components::{Route, Router, Routes};
use leptos_router::hooks::use_location;
use leptos_router::path;
use wasm_bindgen::JsCast;

use crate::command_box::CommandBox;
use crate::folder::folder;
use crate::link::Session;
use crate::pages::*;
use crate::shell::*;
use crate::state::{Ctx, use_ctx};

#[component]
pub fn App(session: Session) -> impl IntoView {
    let ctx = Ctx::provide(session);
    let shortcuts = window_event_listener(leptos::ev::keydown, move |e| press_shortcut(ctx, &e));
    on_cleanup(move || shortcuts.remove());
    view! {
        <Router base=folder()>
            <div class="app">
                <Sidebar/>
                <div class="body">
                    <TopBar/>
                    <LinkBanner/>
                    <ControlBar/>
                    <main>
                        <Routes fallback=|| view! { <NotFound/> }>
                            <Route path=path!("/") view=BenchPage/>
                            <Route path=path!("/subsystem/:key") view=SubsystemPage/>
                            <Route path=path!("/telemetry") view=TelemetryPage/>
                            <Route path=path!("/compare") view=ComparePage/>
                            <Route path=path!("/commands") view=CommandsPage/>
                            <Route path=path!("/runsheets") view=RunsheetsPage/>
                            <Route path=path!("/events") view=EventsPage/>
                            <Route path=path!("/packets") view=PacketsPage/>
                            <Route path=path!("/traffic") view=TrafficPage/>
                            <Route path=path!("/tests") view=TestsPage/>
                            <Route path=path!("/interfaces") view=InterfacesPage/>
                            <Route path=path!("/recordings") view=RecordingsPage/>
                        </Routes>
                        <CommandBox/>
                    </main>
                </div>
                <PageWatch/>
                <ScrollButtons/>
                <Toasts/>
                <Palette/>
                <SettingsDialog/>
            </div>
        </Router>
    }
}

/// Tidies up after the page that was left.
#[component]
fn PageWatch() -> impl IntoView {
    let ctx = use_ctx();
    let path = use_location().pathname;
    Effect::new(move |before: Option<()>| {
        path.track();
        if before.is_some() {
            // The page that was left is gone one frame later.
            request_animation_frame(move || ctx.renew_listeners());
        }
    });
}

fn is_typing(e: &KeyboardEvent) -> bool {
    let target = e.target().and_then(|t| t.dyn_into::<web_sys::Element>().ok());
    target.is_some_and(|t| matches!(t.tag_name().as_str(), "INPUT" | "SELECT" | "TEXTAREA"))
}

fn press_shortcut(ctx: Ctx, e: &KeyboardEvent) {
    let has_ctrl = e.ctrl_key() || e.meta_key();
    match e.key().as_str() {
        "k" if has_ctrl => {
            ctx.shows_settings.set(false);
            ctx.shows_palette.update(|p| *p = !*p);
        }
        "b" if has_ctrl => ctx.settings.keeps_sidebar.update(|k| *k = !*k),
        "/" if !is_typing(e) => ctx.desk.ask_for_focus(),
        "Escape" => {
            ctx.shows_palette.set(false);
            ctx.shows_settings.set(false);
            ctx.shows_drawer.set(false);
            return;
        }
        _ => return,
    }
    e.prevent_default();
}
