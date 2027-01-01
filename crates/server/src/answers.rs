//! Answers to requests that change something, and who may make them.

use std::net::SocketAddr;

use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};

use crate::access::Visitor;
use crate::web::{Shared, is_our_page};

/// Why something was not done, in words for the user.
pub struct Problem(pub StatusCode, pub String);

impl IntoResponse for Problem {
    fn into_response(self) -> Response {
        (self.0, self.1).into_response()
    }
}

pub type Answer<T = StatusCode> = Result<T, Problem>;

pub fn refused(text: impl Into<String>) -> Problem {
    Problem(StatusCode::CONFLICT, text.into())
}

pub fn failed(problem: impl std::fmt::Display) -> Problem {
    Problem(StatusCode::INTERNAL_SERVER_ERROR, problem.to_string())
}

/// Work that waits for the disk, which must not hold up others.
pub async fn blocking<T: Send + 'static>(work: impl FnOnce() -> Answer<T> + Send + 'static) -> Answer<T> {
    tokio::task::spawn_blocking(work).await.map_err(failed)?
}

/// What belongs to the mission: its runsheets, and what the Bench page shows.
/// Only whoever has control changes it, because it may be used right now.
pub fn check_may_change(shared: &Shared, from: SocketAddr, headers: &HeaderMap) -> Answer<()> {
    let visitor = check(shared, from, headers, Visitor::may_command)?;
    if shared.hub.control.is_with(&visitor) {
        return Ok(());
    }
    Err(Problem(StatusCode::FORBIDDEN, shared.hub.control.refusal()))
}

/// A device that has got control also manages the recordings.
pub fn check_may_manage_recordings(shared: &Shared, from: SocketAddr, headers: &HeaderMap) -> Answer<()> {
    let may = |visitor: &Visitor| {
        visitor.may_manage_recordings() || (visitor.is_device() && shared.hub.control.is_with(visitor))
    };
    check(shared, from, headers, may).map(|_| ())
}

fn check(shared: &Shared, from: SocketAddr, headers: &HeaderMap, may: impl Fn(&Visitor) -> bool) -> Answer<Visitor> {
    if !is_our_page(headers) {
        return Err(Problem(StatusCode::FORBIDDEN, "Another web page asked for this. It can only look".into()));
    }
    let visitor = shared.access.who(from, headers)?;
    if may(&visitor) { Ok(visitor) } else { Err(Problem(StatusCode::FORBIDDEN, visitor.refusal())) }
}
