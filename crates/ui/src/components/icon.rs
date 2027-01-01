//! Line drawings, 24 by 24, in the colour of the text around them.

use leptos::prelude::*;

pub fn icon(name: &'static str) -> impl IntoView {
    view! { <svg class="icon" viewBox="0 0 24 24" aria-hidden="true" inner_html=drawing(name)></svg> }
}

#[rustfmt::skip]
fn drawing(name: &str) -> &'static str {
    match name {
        "bench" => r#"<rect x="3.5" y="4" width="7" height="7" rx="1.8"/><rect x="13.5" y="4" width="7" height="7" rx="1.8"/><rect x="3.5" y="14" width="7" height="6" rx="1.8"/><rect x="13.5" y="14" width="7" height="6" rx="1.8"/>"#,
        "traffic" => r#"<path d="M4 19.500h16M6.500 16v-4M10.500 16V8M14.500 16v-6M18.500 16V5"/>"#,
        "telemetry" => r#"<path d="M3 13h3.5l2.5-7 4.5 13 3-8 1 2H21"/>"#,
        "commands" => r#"<path d="m5 7 5 5-5 5M12.5 18H19"/>"#,
        "events" => r#"<path d="M6 16.5V11a6 6 0 0 1 12 0v5.5l1.5 1.5h-15zM10 20.5h4"/>"#,
        "packets" => r#"<path d="M8 4H6.5A1.5 1.5 0 0 0 5 5.500V10l-2 2 2 2v4.500A1.5 1.5 0 0 0 6.500 20H8M16 4h1.500A1.500 1.500 0 0 1 19 5.500V10l2 2-2 2v4.500a1.500 1.500 0 0 1-1.500 1.500H16M10 12h.01M14 12h.01"/>"#,
        "tests" => r#"<path d="m4 6.500 1.500 1.500L8.500 5M4 16.500 5.500 18l3-3M12 7h8M12 17h8"/>"#,
        "search" => r#"<circle cx="11" cy="11" r="6.500"/><path d="m16 16 4.500 4.500"/>"#,
        "sidebar" => r#"<rect x="3.500" y="4.500" width="17" height="15" rx="2.500"/><path d="M9.500 4.500v15"/>"#,
        "settings" => r#"<path d="M4 7h9M17 7h3M4 17h3M11 17h9"/><circle cx="15" cy="7" r="2"/><circle cx="9" cy="17" r="2"/>"#,
        "expand" => r#"<path d="M14 4.500h5.500V10M19.500 4.500 13.500 10.500M10 19.500H4.500V14M4.500 19.500l6-6"/>"#,
        "close" => r#"<path d="m6 6 12 12M18 6 6 18"/>"#,
        "pause" => r#"<path d="M9 5.500v13M15 5.500v13"/>"#,
        "play" => r#"<path d="M8 5.500v13l10.500-6.500z"/>"#,
        "up" => r#"<path d="M12 19V5.500M6 11l6-6 6 6"/>"#,
        "lock" => r#"<rect x="5.500" y="11" width="13" height="9" rx="2"/><path d="M8.500 11V8a3.500 3.500 0 0 1 7 0v3"/>"#,
        "line" => r#"<path d="M4 19h16M5 14l4-5 4 3 6-7"/>"#,
        "table" => r#"<rect x="4" y="5" width="16" height="14" rx="2"/><path d="M4 10h16M4 14.500h16M10 10v9"/>"#,
        "sun" => r#"<circle cx="12" cy="12" r="4"/><path d="M12 3v1.500M12 19.500V21M3 12h1.500M19.500 12H21M5.600 5.600l1.100 1.100M17.300 17.300l1.100 1.100M18.400 5.600l-1.100 1.100M6.700 17.300l-1.100 1.100"/>"#,
        "moon" => r#"<path d="M19.500 14.500A8 8 0 0 1 9.500 4.500a8 8 0 1 0 10 10z"/>"#,
        "screen" => r#"<rect x="3.500" y="5" width="17" height="11" rx="2"/><path d="M9 20h6M12 16v4"/>"#,
        "ok" => r#"<path d="m5.500 12.500 4.500 4.500 8.500-10"/>"#,
        "warn" => r#"<path d="M12 5 3.500 19.500h17zM12 10.500v4M12 17h.01"/>"#,
        "alarm" => r#"<path d="M8.500 3.500h7l5 5v7l-5 5h-7l-5-5v-7zM12 8v5M12 16h.01"/>"#,
        "stale" => r#"<circle cx="12" cy="12" r="8" stroke-dasharray="3 3.300"/><path d="M12 8v4.500l2.500 1.500"/>"#,
        "plus" => r#"<path d="M12 5.500v13M5.500 12h13"/>"#,
        "minus" => r#"<path d="M5.500 12h13"/>"#,
        "back" => r#"<path d="M14.500 6 8.500 12l6 6"/>"#,
        "forward" => r#"<path d="m9.500 6 6 6-6 6"/>"#,
        "down" => r#"<path d="m7 10 5 5 5-5"/>"#,
        "rise" => r#"<path d="M7 17 17 7M9 7h8v8"/>"#,
        "fall" => r#"<path d="m7 7 10 10M17 9v8H9"/>"#,
        "more" => r#"<path d="M5.500 12h.01M12 12h.01M18.500 12h.01" stroke-width="2.600"/>"#,
        "compare" => r#"<path d="M4 16c3 0 4-9 8-9s4 5 8 5M4 9c3 0 5 8 9 8 3 0 4-8 7-8" /> "#,
        "clock" => r#"<circle cx="12" cy="12" r="8"/><path d="M12 7.500V12l3 2"/>"#,
        "grip" => r#"<path d="M9 6.500h.01M15 6.500h.01M9 12h.01M15 12h.01M9 17.500h.01M15 17.500h.01" stroke-width="2.200"/>"#,
        "chev-up" => r#"<path d="m7 14 5-5 5 5"/>"#,
        "from-here" => r#"<path d="M6 5.500v13M10 6.500v11l8.500-5.500z"/>"#,
        "broken" => r#"<path d="M5 5h14v5l-3 2 3 2v5H5v-5l3-2-3-2z"/>"#,
        "pin" => r#"<path d="M9 4.500h6l-.800 6 3.300 3.500h-11l3.300-3.500zM12 14v6"/>"#,
        "ring" => r#"<circle cx="12" cy="12" r="6"/>"#,
        "diamond" => r#"<path d="m12 3.500 8.500 8.500-8.500 8.500L3.500 12z"/>"#,
        "diamond-full" => {
            r#"<path d="m12 3.500 8.500 8.500-8.500 8.500L3.500 12z"/><path fill="currentColor" d="m12 9.500 2.500 2.500-2.500 2.500L9.500 12z"/>"#
        }
        "dot" => r#"<circle cx="12" cy="12" r="3.500" fill="currentColor"/>"#,
        "star" => r#"<path d="m12 4 2.400 5 5.500.700-4 3.800 1 5.400-4.900-2.600-4.900 2.600 1-5.400-4-3.800 5.500-.700z"/>"#,
        "note" => r#"<path d="M5 5h14v9.500L14.500 19H5zM19 14.500h-4.500V19M8.500 9h7M8.500 12.500h4"/>"#,
        "queue" => r#"<path d="M9 6.500h11M9 12h11M9 17.500h7"/><circle cx="5" cy="6.500" r="1"/><circle cx="5" cy="12" r="1"/><circle cx="5" cy="17.500" r="1"/>"#,
        "stop" => r#"<rect x="7" y="7" width="10" height="10" rx="1.500"/>"#,
        "arrow-down" => r#"<path d="M12 5v13.500M6 13l6 6 6-6"/>"#,
        "download" => r#"<path d="M12 4.500v10.500M7.500 10.500 12 15l4.500-4.500M5 19.500h14"/>"#,
        "upload" => r#"<path d="M12 15V4.500M7.500 9 12 4.500 16.500 9M5 19.500h14"/>"#,
        "folder" => r#"<path d="M3.500 7A1.500 1.500 0 0 1 5 5.500h4.500l2 2.500H19A1.500 1.500 0 0 1 20.500 9.500V17a1.500 1.500 0 0 1-1.500 1.500H5A1.500 1.500 0 0 1 3.500 17z"/>"#,
        "trash" => r#"<path d="M5 7h14M9.500 7V4.500h5V7M7 7l.800 12.500h8.400L17 7M10.500 10.500v5.500M13.500 10.500v5.500"/>"#,
        "person" => r#"<circle cx="12" cy="8.500" r="3.700"/><path d="M5 19.500a7 7 0 0 1 14 0"/>"#,
        "plug" => r#"<path d="M9 3.500v5M15 3.500v5M6.500 8.500h11v3a5.500 5.500 0 0 1-11 0zM12 17v3.500"/>"#,
        "key" => r#"<circle cx="8.500" cy="15.500" r="4"/><path d="m11.500 12.500 8-8M16 8l2.500 2.500"/>"#,
        "eye" => r#"<path d="M3 12s3.300-6 9-6 9 6 9 6-3.300 6-9 6-9-6-9-6z"/><circle cx="12" cy="12" r="2.600"/>"#,
        "eye-off" => r#"<path d="M3 12s3.300-6 9-6 9 6 9 6-3.300 6-9 6-9-6-9-6z"/><circle cx="12" cy="12" r="2.600"/><path d="M5 19 19 5"/>"#,
        "chevron" => r#"<path d="m9.500 6 6 6-6 6"/>"#,
        _ => "",
    }
}
