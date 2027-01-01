//! Keeps what the Bench page shows, next to the mission file.

use firstbeep_core::mission::Layout;
use leptos::prelude::Set;

use super::Ctx;
use crate::link::{bench_file, request};

pub(super) fn load() -> Layout {
    Layout::of_file(&bench_file())
}

/// Keeps a choice and shows it. An error says why it was not kept.
pub async fn save(ctx: Ctx, layout: Layout) -> Result<(), String> {
    let text = if layout == Layout::everything() { String::new() } else { layout.to_text() };
    request("POST", "/bench", Some(text.into())).await?;
    // Every other screen is told by the server.
    ctx.bench.try_set(layout);
    Ok(())
}
