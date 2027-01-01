//! Settings and lists kept in the browser between visits.

use firstbeep_core::mission::{mission, standard};
use firstbeep_core::proto::Standard;
use leptos::prelude::window;

/// Separates entries that contain line breaks.
pub const RECORD: char = '\u{1e}';

fn storage() -> Option<web_sys::Storage> {
    window().local_storage().ok().flatten()
}

pub fn load(key: &str) -> Option<String> {
    storage()?.get_item(&format!("gl.{key}")).ok().flatten()
}

/// Reads a value, unless it is missing or makes no sense.
pub fn load_value<T: std::str::FromStr>(key: &str, is_valid: impl Fn(&T) -> bool) -> Option<T> {
    load(key)?.parse().ok().filter(is_valid)
}

/// Saving can fail, for example in a private window. The app works without it.
pub fn save(key: &str, value: &str) {
    if let Some(storage) = storage() {
        let _ = storage.set_item(&format!("gl.{key}"), value);
    }
}

pub fn load_lines(key: &str) -> Vec<String> {
    load(key).unwrap_or_default().lines().map(str::to_string).collect()
}

/// Key for something that only makes sense in one packet standard and mission,
/// such as a runsheet with its commands.
pub fn per_standard(key: &str) -> String {
    // A mission has commands of its own.
    match standard() {
        Standard::Pus => format!("{}.{key}", mission().name),
        other => format!("{}.{}.{key}", mission().name, other.key()),
    }
}
