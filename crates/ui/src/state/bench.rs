//! Keeps what the Bench page shows, next to the mission file.

use firstbeep_core::mission::Layout;
use leptos::prelude::Set;

use super::Ctx;
use crate::link::{bench_file, request};

pub(super) fn load() -> Layout {
    Layout::read(&bench_file())
}

/// Keeps a choice and shows it. An error says why it was not kept.
pub async fn save(ctx: Ctx, layout: Layout) -> Result<(), String> {
    request("POST", "/bench", Some(layout.to_file().into())).await?;
    // Every other screen is told by the server.
    ctx.bench.try_set(layout);
    Ok(())
}
