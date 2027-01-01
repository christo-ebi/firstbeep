use leptos::prelude::*;

use crate::folder::in_folder;
use crate::link::report_address;

/// Opens the report on something that began at `started`, in a new tab. Nothing
/// where there is no server to write one.
pub fn report_link(started: f64) -> impl IntoView {
    report_address(started).map(|address| {
        view! {
            <a
                class="link"
                href=in_folder(&address)
                target="_blank"
                rel="external noopener"
                title="Opens a page to print or to mail"
            >
                "Report"
            </a>
        }
    })
}
