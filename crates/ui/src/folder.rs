//! The folder that the app is served from. Usually that is the top of an address.
//! The public demo is in a folder, such as `/firstbeep/`, next to other pages.
//!
//! Everywhere else in the app, addresses begin at the app: `/events`. They pass
//! through here where the browser sees them: in links, and in questions to the
//! server. The router adds the folder by itself when it goes to a page.

use std::sync::OnceLock;

use leptos::prelude::{Get, Memo, document};
use leptos_router::hooks::use_location;

/// Such as `/firstbeep`, or nothing at the top of an address.
pub fn folder() -> &'static str {
    static FOLDER: OnceLock<String> = OnceLock::new();
    // The page names its folder in its <base>.
    FOLDER.get_or_init(|| folder_in(&document().base_uri().ok().flatten().unwrap_or_default()))
}

/// The address of something in the app, as a browser needs it.
pub fn in_folder(address: &str) -> String {
    format!("{}{address}", folder())
}

/// The other way round: where in the app a path of the browser is.
pub fn in_app(path: &str) -> String {
    without(folder(), path)
}

/// Where in the app the user is, such as `/subsystem/EPS`.
pub fn use_path() -> Memo<String> {
    let path = use_location().pathname;
    Memo::new(move |_| in_app(&path.get()))
}

/// The folder in `https://name.github.io/firstbeep/`.
fn folder_in(base: &str) -> String {
    let after_scheme = base.split_once("://").map_or("", |(_, rest)| rest);
    let path = after_scheme.split_once('/').map_or("", |(_, path)| path);
    let folder = path.rsplit_once('/').map_or("", |(folder, _)| folder);
    if folder.is_empty() { String::new() } else { format!("/{folder}") }
}

fn without(folder: &str, path: &str) -> String {
    let rest = path.strip_prefix(folder).filter(|rest| rest.is_empty() || rest.starts_with('/'));
    // Some servers, such as GitHub Pages, add a slash at the end.
    let page = rest.unwrap_or(path).trim_end_matches('/');
    if page.is_empty() { "/".into() } else { page.into() }
}

#[cfg(test)]
mod tests {
    use super::{folder_in, without};

    #[test]
    fn finds_the_folder() {
        assert_eq!(folder_in("http://127.0.0.1:8090/"), "");
        assert_eq!(folder_in("https://name.github.io/firstbeep/"), "/firstbeep");
        assert_eq!(folder_in("https://lab.example/tools/firstbeep/"), "/tools/firstbeep");
        assert_eq!(folder_in(""), "");
    }

    #[test]
    fn a_path_in_the_app_has_no_folder() {
        assert_eq!(without("", "/events"), "/events");
        assert_eq!(without("/firstbeep", "/firstbeep/subsystem/EPS"), "/subsystem/EPS");
        assert_eq!(without("/firstbeep", "/firstbeep"), "/");
        assert_eq!(without("/firstbeep", "/firstbeep/"), "/");
        assert_eq!(without("/firstbeep", "/firstbeep/recordings/"), "/recordings");
        // Another folder that only begins the same.
        assert_eq!(without("/firstbeep", "/firstbeep-old/events"), "/firstbeep-old/events");
    }
}
