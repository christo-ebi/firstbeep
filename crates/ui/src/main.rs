//! The screens of the ground system, compiled to WebAssembly.
//!
//! - `app`: routes and keyboard shortcuts
//! - `state`: what the screens share, and the session with the spacecraft
//! - `pages`: one module per page
//! - `link`: the connection to the server
//! - `components`: small pieces used on several pages
//! - `charts`, `command_box`, `shell`: the larger pieces
//! - `browser`: calls into the browser that can fail

mod app;
mod browser;
mod cards;
mod charts;
mod command_box;
mod components;
mod folder;
mod link;
mod pages;
mod shell;
mod state;

use std::time::Duration;

use leptos::prelude::*;
use wasm_bindgen::{JsCast, JsValue};

/// Explains a crash on a page outside the app, which has just stopped. The code
/// is written so that this does not happen; this is for what was overlooked.
fn report_crash(info: &std::panic::PanicHookInfo) {
    console_error_panic_hook::hook(info);
    report(&"crash".into(), &info.to_string());
}

/// Shows a page outside the app that explains a problem.
fn report(kind: &JsValue, detail: &str) {
    let show = js_sys::Reflect::get(&window(), &"firstbeepProblem".into());
    if let Some(show) = show.ok().and_then(|f| f.dyn_into::<js_sys::Function>().ok()) {
        let _ = show.call2(&JsValue::NULL, kind, &detail.into());
    }
}

fn main() {
    std::panic::set_hook(Box::new(report_crash));
    // The framework has a way of its own, but only once the app is there.
    wasm_bindgen_futures::spawn_local(async {
        match link::start().await {
            Ok(session) => show(move || view! { <app::App session=session/> }),
            Err(link::Halt::SignIn) => {
                let has_ended = link::take_ended();
                show(move || view! { <shell::SignIn has_ended=has_ended/> });
            }
            Err(link::Halt::Problem(problem)) => report(&"load".into(), &problem),
        }
    });
}

/// Puts the app, or the form to sign in, in place of the loading screen, which fades out over it.
fn show<V: IntoView + 'static>(what: impl FnOnce() -> V + 'static) {
    mount_to_body(what);
    if let Some(loading) = document().get_element_by_id("boot") {
        let _ = loading.class_list().add_1("gone");
        set_timeout(move || loading.remove(), Duration::from_millis(450));
    }
}
