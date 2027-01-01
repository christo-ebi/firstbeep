//! The packets themselves, with every byte explained.

mod damage;
mod gap;
mod inspector;
mod list;
mod live;

use leptos::prelude::*;

use crate::components::PageHead;
pub use list::PacketPanel;

#[component]
pub fn PacketsPage() -> impl IntoView {
    view! {
        <div class="page">
            <PageHead title="Packets" text="Raw CCSDS packets, decoded field by field."/>
            <PacketPanel subsystem=None/>
        </div>
    }
}
