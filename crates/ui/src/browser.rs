//! Calls into the browser that can fail. A failure never stops the app: each
//! function here falls back to something harmless.

use std::cell::Cell;

use leptos::prelude::{document, window};
use wasm_bindgen::{JsCast, JsValue};
use web_sys::{Element, HtmlElement};

use crate::folder;

/// What the time on the page follows.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Clock {
    /// The clock of this device.
    Own,
    /// The server's, which is so many seconds ahead of this device.
    Ahead(f64),
    /// None: a recording, or a connection that is lost.
    Stopped(f64),
}

thread_local! {
    static CLOCK: Cell<Clock> = const { Cell::new(Clock::Own) };
}

pub fn set_clock(clock: Clock) {
    CLOCK.set(clock);
}

/// The time that the page shows and works with, in seconds since 1970, UTC.
pub fn now() -> f64 {
    match CLOCK.get() {
        Clock::Own => own_clock(),
        Clock::Ahead(seconds) => own_clock() + seconds,
        Clock::Stopped(t) => t,
    }
}

/// The clock of this device, for measuring how long something takes.
pub fn own_clock() -> f64 {
    js_sys::Date::now() / 1000.0
}

/// Keeps a text until the tab is closed.
pub fn save_for_tab(key: &str, value: &str) {
    if let Some(storage) = window().session_storage().ok().flatten() {
        let _ = storage.set_item(&format!("gl.{key}"), value);
    }
}

pub fn load_for_tab(key: &str) -> Option<String> {
    window().session_storage().ok().flatten()?.get_item(&format!("gl.{key}")).ok().flatten()
}

/// Loads the page anew at an address of the app.
pub fn go_to(address: &str) {
    let _ = window().location().assign(&folder::in_folder(address));
}

pub fn reload() {
    let _ = window().location().reload();
}

/// Width and height of the window in pixels.
pub fn window_size() -> (f64, f64) {
    let number = |v: Result<JsValue, JsValue>, usual| v.ok().and_then(|v| v.as_f64()).unwrap_or(usual);
    (number(window().inner_width(), 1280.0), number(window().inner_height(), 800.0))
}

pub fn media_matches(query: &str) -> Option<bool> {
    window().match_media(query).ok().flatten().map(|m| m.matches())
}

/// The user asked their device for less movement.
pub fn prefers_calm() -> bool {
    media_matches("(prefers-reduced-motion: reduce)").unwrap_or(false)
}

pub fn set_root_attribute(name: &str, value: &str) {
    if let Some(root) = document().document_element() {
        let _ = root.set_attribute(name, value);
    }
}

/// Value of a style property of an element, such as a colour of the theme.
pub fn style_of(element: &Element, property: &str) -> String {
    let style = window().get_computed_style(element).ok().flatten();
    style.and_then(|s| s.get_property_value(property).ok()).unwrap_or_default().trim().to_string()
}

pub fn find(selector: &str) -> Option<Element> {
    document().query_selector(selector).ok().flatten()
}

pub fn focus(selector: &str) {
    if let Some(element) = find(selector).and_then(|e| e.dyn_into::<HtmlElement>().ok()) {
        let _ = element.focus();
    }
}

/// False if this device knows that it has no network. That it has one does not
/// mean that anything can be reached.
pub fn has_network() -> bool {
    window().navigator().on_line()
}

/// Path in the app and query of the page, such as `/subsystem/EPS` and `?t=1`.
pub fn address() -> (String, String) {
    let location = window().location();
    (folder::in_app(&location.pathname().unwrap_or_default()), location.search().unwrap_or_default())
}

/// True while the user is selecting text, so that a drag does not navigate away.
pub fn is_selecting_text() -> bool {
    window().get_selection().ok().flatten().is_some_and(|s| !s.is_collapsed())
}

/// A link that saves text as a file.
pub fn text_file(text: &str) -> String {
    format!("data:text/plain;charset=utf-8,{}", String::from(js_sys::encode_uri_component(text)))
}
