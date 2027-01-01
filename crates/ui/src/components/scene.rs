//! The satellite over its ground station, which is also on the loading screen.

/// The drawing. What it does depends on the class around it, see `screens.css`.
/// Gradients are found by ID, so each copy on a page needs a `name` of its own.
pub fn scene(name: &str) -> String {
    include_str!("../../satellite.html").replace("gl-", &format!("{name}-"))
}
