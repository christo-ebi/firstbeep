//! Who is asking, and what they may do. Everything that the server does for
//! someone starts with [`Access::who`].
//!
//! - this file: tells who it is, and turns away whoever has not signed in
//! - `known`: the users, read again whenever their file changes
//! - `sessions`: who has signed in
//! - `guesses`: slows down whoever tries passwords
//! - `routes`: signing in and out
//!
//! Without users, it depends on the device: this computer may do everything.
//! Others may only look, until someone gives them control. That is up to
//! `control`; here it is only said who may have it.

mod guesses;
mod known;
mod routes;
mod sessions;

use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use axum::extract::{ConnectInfo, Request, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use firstbeep_link::record::now;
use firstbeep_users::{Role, fingerprint, new_token, write_private};
use tokio::sync::Semaphore;

use crate::answers::Problem;
use crate::web::{Shared, has_trusted_name, is_here};
use guesses::Guesses;
use known::Known;
pub use routes::routes;
use sessions::Sessions;

/// Signs what `firstbeep test` does. No user can have a name with a space.
const PROGRAM: &str = "firstbeep test";
/// Key of this computer, while there are no users.
pub const HOME: &str = "here";
const SECOND: i64 = 1_000_000_000;
/// How often it is looked whether someone who is connected may still be.
const LOOK_EVERY: Duration = Duration::from_millis(500);
/// How often it is written down when sessions were last used.
const SAVE_EVERY: Duration = Duration::from_secs(300);

/// Someone who is asking for something.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Visitor {
    /// Empty while nobody has to sign in.
    pub name: String,
    /// Tells them from everyone else, see `control`. Empty for someone who can
    /// never have control, or a program.
    pub key: String,
    role: Role,
    proof: Proof,
}

/// How it is known who it is.
#[derive(Clone, PartialEq, Eq, Debug)]
enum Proof {
    /// There are no users, so only the device counts.
    Device,
    /// The fingerprint of the token in the cookie.
    Session(String),
    /// A program that can read the files of whoever runs the server.
    Program,
}

impl Visitor {
    /// What to call the role. Empty while nobody has to sign in.
    pub fn role_name(&self) -> &'static str {
        if self.proof == Proof::Device { "" } else { self.role.name() }
    }

    /// Nobody has to sign in, so only the device is known.
    pub fn is_device(&self) -> bool {
        self.proof == Proof::Device
    }

    /// May take control without asking for it.
    pub fn may_take_control(&self) -> bool {
        self.role == Role::Admin
    }

    /// If they have control.
    pub fn may_command(&self) -> bool {
        self.role.may_command()
    }

    pub fn may_manage_recordings(&self) -> bool {
        self.role.may_manage_recordings()
    }

    /// Without users, a device that can only look may write notes all the same.
    pub fn may_write_notes(&self) -> bool {
        self.role.may_command() || self.proof == Proof::Device
    }

    /// Says why something is not allowed.
    pub fn refusal(&self) -> String {
        match self.proof {
            Proof::Device => {
                "This device can only look. Changes and commands come from the computer that runs the server".into()
            }
            _ => format!("{} is signed in as {}, and may not do this", self.name, self.role.name()),
        }
    }
}

/// Why nobody is let in.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Closed {
    /// They have not signed in, or not for a long time.
    SignInFirst,
    /// The users file cannot be used, so nobody can sign in.
    Broken(String),
}

impl From<Closed> for Problem {
    fn from(closed: Closed) -> Problem {
        match closed {
            Closed::SignInFirst => Problem(StatusCode::UNAUTHORIZED, "Sign in first".into()),
            Closed::Broken(_) => Problem(StatusCode::SERVICE_UNAVAILABLE, BROKEN.into()),
        }
    }
}

/// The details are for whoever runs the server, not for everyone on the network.
const BROKEN: &str = "Nobody can sign in, because the users file cannot be used. The log of the server says why";

pub struct Access {
    lets_others_take: bool,
    /// The port tells servers on one computer apart, which share their cookies.
    cookie: String,
    sessions_file: PathBuf,
    /// Fingerprint of the token for programs. None if it could not be written.
    program: Option<String>,
    shared: Mutex<Inner>,
    /// Held while sessions are written, so that older ones never replace newer ones.
    saving: Mutex<()>,
    /// Checking passwords takes much memory and time, so it is done one at a time.
    checking: Arc<Semaphore>,
}

struct Inner {
    known: Known,
    sessions: Sessions,
    guesses: Guesses,
}

fn lock<T>(what: &Mutex<T>) -> MutexGuard<'_, T> {
    what.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Access {
    /// `token_file` is where programs of the same user find their token.
    pub fn open(users: &Path, token_file: &Path, port: u16, lets_others_take: bool) -> Result<Arc<Access>, String> {
        let known = Known::load(users.to_owned());
        println!("{}", known.describe());
        let sessions_file = users.with_extension("sessions");
        let sessions = Sessions::read(&std::fs::read_to_string(&sessions_file).unwrap_or_default());
        let token = new_token()?;
        let written = write_private(token_file, &format!("{token}\n"));
        if let Err(problem) = &written {
            eprintln!("{}: {problem}. `firstbeep test` cannot sign in", token_file.display());
        }
        let access = Arc::new(Access {
            lets_others_take,
            cookie: format!("firstbeep-{port}"),
            sessions_file,
            program: written.is_ok().then(|| fingerprint(&token)),
            shared: Mutex::new(Inner { known, sessions, guesses: Guesses::default() }),
            saving: Mutex::new(()),
            checking: Arc::new(Semaphore::new(1)),
        });
        let saver = Arc::downgrade(&access);
        let save = move || {
            loop {
                std::thread::sleep(SAVE_EVERY);
                let Some(access) = saver.upgrade() else { return };
                access.save_sessions();
            }
        };
        std::thread::Builder::new().name("sessions".into()).spawn(save).map_err(|e| e.to_string())?;
        Ok(access)
    }

    /// Who is asking. Counts as use of their session.
    pub fn who(&self, from: SocketAddr, headers: &HeaderMap) -> Result<Visitor, Closed> {
        let mut inner = lock(&self.shared);
        let proof = match inner.known.users() {
            Err(problem) => return Err(Closed::Broken(problem)),
            Ok(None) => {
                let device = self.token(headers, &self.device_cookie()).map(|token| format!("device:{token}"));
                let (key, role) = match device {
                    _ if is_here(from, headers) => (HOME.into(), Role::Admin),
                    Some(key) => (key, if self.lets_others_take { Role::Admin } else { Role::Operator }),
                    None => (String::new(), Role::Viewer),
                };
                return Ok(Visitor { name: String::new(), key, role, proof: Proof::Device });
            }
            Ok(Some(_)) if self.is_program(from, headers) => Proof::Program,
            Ok(Some(_)) => Proof::Session(self.token(headers, &self.cookie).ok_or(Closed::SignInFirst)?),
        };
        inner.check(proof)
    }

    /// The same visitor as things are now. An error if they may not be here any
    /// more, because the session has ended or the users have changed.
    pub fn again(&self, visitor: &Visitor) -> Result<Visitor, Closed> {
        let mut inner = lock(&self.shared);
        match (inner.known.users(), &visitor.proof) {
            (Err(problem), _) => Err(Closed::Broken(problem)),
            (Ok(None), Proof::Device) => Ok(visitor.clone()),
            (Ok(None), _) | (Ok(Some(_)), Proof::Device) => Err(Closed::SignInFirst),
            (Ok(Some(_)), proof) => inner.check(proof.clone()),
        }
    }

    /// Ends when the visitor may not be here any more, or may do something else
    /// than before. An open page counts as use, so a screen on the wall does not
    /// go dark in the middle of a test.
    pub async fn until_changed(&self, visitor: &Visitor) {
        while self.again(visitor).as_ref() == Ok(visitor) {
            tokio::time::sleep(LOOK_EVERY).await;
        }
    }

    /// Whether there are users, and then the keys of those who may command.
    /// An error if that is not known at the moment.
    pub fn commanders(&self) -> Result<Option<Vec<String>>, String> {
        let mut inner = lock(&self.shared);
        let users = inner.known.users()?;
        let key = |users: &firstbeep_users::Users| {
            users.iter().filter(|user| user.role.may_command()).map(|user| key_of(&user.name)).collect()
        };
        Ok(users.map(key))
    }

    /// Tells devices apart that do not have to sign in.
    fn device_cookie(&self) -> String {
        format!("{}-device", self.cookie)
    }

    /// Whether it is a program on this computer that knows the token.
    fn is_program(&self, from: SocketAddr, headers: &HeaderMap) -> bool {
        let given = headers.get(header::AUTHORIZATION).and_then(|value| value.to_str().ok()?.strip_prefix("Bearer "));
        // Fingerprints are compared, so the time says nothing about the token.
        let is_right = given.is_some_and(|token| self.program.as_ref() == Some(&fingerprint(token)));
        is_right && is_here(from, headers)
    }

    /// The fingerprint of the token in a cookie.
    fn token(&self, headers: &HeaderMap, cookie: &str) -> Option<String> {
        let cookies = headers.get_all(header::COOKIE).iter().filter_map(|value| value.to_str().ok());
        let mut pairs = cookies.flat_map(|text| text.split(';')).filter_map(|pair| pair.trim().split_once('='));
        pairs.find(|(name, _)| *name == cookie).map(|(_, token)| fingerprint(token))
    }

    fn save_sessions(&self) {
        let _one_at_a_time = lock(&self.saving);
        let Some(text) = lock(&self.shared).sessions.take_changes(now()) else { return };
        if let Err(problem) = write_private(&self.sessions_file, &text) {
            eprintln!("{}: {problem}. After a restart, people may have to sign in again", self.sessions_file.display());
            lock(&self.shared).sessions.keep_changes();
        }
    }
}

/// The same person on every device.
fn key_of(user: &str) -> String {
    format!("user:{user}")
}

impl Inner {
    fn check(&mut self, proof: Proof) -> Result<Visitor, Closed> {
        let Proof::Session(key) = &proof else {
            return Ok(Visitor { name: PROGRAM.into(), key: String::new(), role: Role::Admin, proof });
        };
        let users = self.known.users().map_err(Closed::Broken)?;
        let user = users.and_then(|users| self.sessions.use_one(key, users, now()));
        let user = user.ok_or(Closed::SignInFirst)?;
        Ok(Visitor { name: user.name.clone(), key: key_of(&user.name), role: user.role, proof })
    }
}

/// Stands before everything but the page itself and signing in.
pub async fn guard(
    State(shared): State<Shared>,
    ConnectInfo(from): ConnectInfo<SocketAddr>,
    request: Request,
    next: Next,
) -> Response {
    // Any web page can make a name of its own lead to this computer, and then read along.
    // With users it would have to sign in, without them the name has to be one of ours.
    let is_open = shared.access.commanders().is_ok_and(|users| users.is_none());
    if is_open && !has_trusted_name(request.headers()) {
        let how = "Open this page by its number, such as http://127.0.0.1:8090, or add users with: firstbeep user add";
        return Problem(StatusCode::FORBIDDEN, how.into()).into_response();
    }
    let mut response = match shared.access.who(from, request.headers()) {
        Ok(_) => next.run(request).await,
        Err(closed) => Problem::from(closed).into_response(),
    };
    // What a person could see must not be there for the next one.
    response.headers_mut().insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    response
}

#[cfg(test)]
mod tests;
