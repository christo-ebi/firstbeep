//! Keeps long-lived signals from collecting listeners that no longer exist.
//!
//! The reactive library (reactive_graph 0.2) does not take a memo or effect off
//! the signals it listened to when it is dropped. That is no problem for the
//! signals of a page, which are dropped with it. Signals that live as long as
//! the app would collect a dead listener for everything ever shown, and use
//! more memory and time with each page change.
//!
//! The cure is to empty the list of listeners right after they were told about
//! a change. Everything that is still alive runs again because of that change,
//! and listens again when it does.

use leptos::prelude::*;
use leptos::reactive::graph::{Source, ToAnySource};

/// Tells the listeners of a signal about a change, and forgets those that are
/// gone.
pub fn renew_listeners<T: Send + Sync + 'static>(signal: RwSignal<T>) {
    signal.notify();
    signal.to_any_source().clear_subscribers();
}
