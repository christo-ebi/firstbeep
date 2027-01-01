use firstbeep_core::traffic::{DownlinkPlan, LinkProfile, Row, Window};
use leptos::prelude::*;

use super::shared::renew_listeners;

/// Traffic at one moment, to compare with later. Kept for this session.
#[derive(Clone, PartialEq)]
pub struct Snapshot {
    pub name: String,
    pub t: f64,
    pub window: Window,
    pub rows: Vec<Row>,
}

/// Most snapshots that are kept.
const MAX_SNAPSHOTS: usize = 6;

/// What the user has set up on the Traffic page.
#[derive(Clone, Copy)]
pub struct Traffic {
    pub snapshots: RwSignal<Vec<Snapshot>>,
    /// The plan being worked on. None until it is changed.
    pub plan: RwSignal<Option<DownlinkPlan>>,
    /// The radio link, if the user wants it to be considered.
    pub link: RwSignal<Option<LinkProfile>>,
}

impl Traffic {
    pub(super) fn renew_listeners(self) {
        renew_listeners(self.snapshots);
        renew_listeners(self.plan);
        renew_listeners(self.link);
    }

    pub(super) fn new() -> Traffic {
        Traffic { snapshots: RwSignal::new(vec![]), plan: RwSignal::new(None), link: RwSignal::new(None) }
    }

    /// Adds a snapshot. The oldest one makes room.
    pub fn save(self, snapshot: Snapshot) {
        self.snapshots.update(|list| {
            if list.len() >= MAX_SNAPSHOTS {
                list.remove(0);
            }
            list.push(snapshot);
        });
    }
}
