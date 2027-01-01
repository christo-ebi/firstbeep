//! Signing in and out. With the page itself, all that is open to everyone.

use std::net::{IpAddr, SocketAddr};
use std::time::Duration;

use axum::Router;
use axum::extract::{ConnectInfo, DefaultBodyLimit, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use firstbeep_link::record::now;
use firstbeep_users::{Kept, fingerprint, new_token, waste_time};

use super::{Access, BROKEN, Closed, lock};
use crate::answers::{Answer, Problem, blocking, failed};
use crate::web::{Shared, is_our_page};

/// How long a browser remembers which device it is, in seconds. None keeps
/// anything for longer.
const LONG: u32 = 400 * 24 * 3600;
/// Longest wait for others whose passwords are being checked.
const PATIENCE: Duration = Duration::from_secs(20);
/// The same for a wrong password and for a name that does not exist.
const WRONG: &str = "The name or the password is wrong";

pub fn routes() -> Router<Shared> {
    Router::new()
        .route("/sign-in", get(how_things_are).post(sign_in))
        .route("/sign-out", post(sign_out))
        .layer(DefaultBodyLimit::max(4 * 1024))
}

/// Tells the page whether someone has to sign in: `open`, `needed`, `in` or
/// `broken`. After `broken`, the next line says why. If nobody has to, another
/// device gets a cookie here, so that it can be told from others.
async fn how_things_are(
    State(shared): State<Shared>,
    ConnectInfo(from): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
) -> Response {
    let access = &shared.access;
    let text = match access.who(from, &headers) {
        // Another device that is here for the first time.
        Ok(visitor) if visitor.is_device() && visitor.key.is_empty() => match new_token() {
            Ok(token) => {
                let cookie = format!("{}={token}; Max-Age={LONG}", access.device_cookie());
                return with_cookie(&headers, &cookie, "open").into_response();
            }
            Err(_) => "open".into(),
        },
        Ok(visitor) if visitor.is_device() => "open".into(),
        Ok(_) => "in".into(),
        Err(Closed::SignInFirst) => "needed".into(),
        Err(Closed::Broken(_)) => format!("broken\n{BROKEN}"),
    };
    ([(header::CACHE_CONTROL, "no-store")], text).into_response()
}

/// The first line of the body is the name, the rest the password.
async fn sign_in(
    State(shared): State<Shared>,
    ConnectInfo(from): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    body: String,
) -> Answer<Response> {
    check_page(&headers)?;
    let access = shared.access;
    let (name, password) = body.split_once('\n').ok_or_else(|| wrong(WRONG))?;
    let (name, password) = (name.trim().to_string(), password.to_string());
    let address = client(from, &headers);
    let turn = tokio::time::timeout(PATIENCE, access.checking.clone().acquire_owned()).await;
    let turn = turn.map_err(|_| busy("Too many are signing in at once. Try again in a moment"))?.map_err(failed)?;
    let old = access.token(&headers, &access.cookie);
    let cookie = access.cookie.clone();
    let token = blocking(move || {
        // Kept until the end, also if the browser does not wait for the answer.
        let _turn = turn;
        access.check_password(&name, &password, address, old)
    })
    .await?;
    let Some(token) = token else { return Ok(StatusCode::NO_CONTENT.into_response()) };
    with_cookie(&headers, &format!("{cookie}={token}"), "")
}

async fn sign_out(State(shared): State<Shared>, headers: HeaderMap) -> Answer<Response> {
    check_page(&headers)?;
    let access = shared.access;
    let cookie = format!("{}=; Max-Age=0", access.cookie);
    if let Some(key) = access.token(&headers, &access.cookie) {
        lock(&access.shared).sessions.end(&key);
        // At once, or a restart would bring the session back.
        blocking(move || {
            access.save_sessions();
            Ok(())
        })
        .await?;
    }
    with_cookie(&headers, &cookie, "")
}

impl Access {
    /// Checks a password and begins a session. Returns its token, or none if
    /// nobody has to sign in.
    pub(super) fn check_password(
        &self,
        name: &str,
        password: &str,
        address: IpAddr,
        old: Option<String>,
    ) -> Answer<Option<String>> {
        let kept: Option<Kept> = {
            let mut inner = lock(&self.shared);
            let users = inner.known.users().map_err(|problem| Problem::from(Closed::Broken(problem)))?;
            let Some(users) = users else { return Ok(None) };
            let kept = users.find(name).map(|user| user.password.clone());
            inner.guesses.begin(name, address, now()).map_err(|seconds| {
                println!("Too many wrong passwords, last from {address}");
                busy(&format!("Too many wrong passwords. Try again in {seconds} s"))
            })?;
            kept
        };
        // Not under the lock, because it takes long.
        let is_right = match &kept {
            Some(kept) => kept.is_of(password),
            None => {
                waste_time(password);
                false
            }
        };
        if !is_right {
            // Without the name: people type passwords into the wrong field.
            println!("Wrong name or password from {address}");
            return Err(wrong(WRONG));
        }
        let token = new_token().map_err(failed)?;
        {
            let mut inner = lock(&self.shared);
            let inner = &mut *inner;
            inner.guesses.was_right(name, address);
            let users = inner.known.users().map_err(|problem| Problem::from(Closed::Broken(problem)))?;
            // The user may have been removed or changed meanwhile.
            let user = users.and_then(|users| users.find(name)).filter(|user| Some(&user.password) == kept.as_ref());
            inner.sessions.begin(fingerprint(&token), user.ok_or_else(|| wrong(WRONG))?, now());
            old.iter().for_each(|old| inner.sessions.end(old));
        }
        println!("{name} signed in from {address}");
        self.save_sessions();
        Ok(Some(token))
    }
}

fn check_page(headers: &HeaderMap) -> Answer<()> {
    if is_our_page(headers) {
        return Ok(());
    }
    Err(Problem(StatusCode::FORBIDDEN, "Another web page tried to connect".into()))
}

fn wrong(text: &str) -> Problem {
    Problem(StatusCode::UNAUTHORIZED, text.into())
}

fn busy(text: &str) -> Problem {
    Problem(StatusCode::TOO_MANY_REQUESTS, text.into())
}

/// Scripts cannot read the cookie, and other pages cannot make the browser send
/// it. It goes when the browser is closed, unless it says how long it stays.
fn with_cookie(headers: &HeaderMap, cookie: &str, text: &'static str) -> Answer<Response> {
    let is_https =
        headers.get("x-forwarded-proto").is_some_and(|value| value.as_bytes().eq_ignore_ascii_case(b"https"));
    let secure = if is_https { "; Secure" } else { "" };
    let cookie = format!("{cookie}; Path=/; HttpOnly; SameSite=Strict{secure}");
    let mut response = match text {
        "" => StatusCode::NO_CONTENT.into_response(),
        text => text.into_response(),
    };
    response.headers_mut().insert(header::SET_COOKIE, HeaderValue::from_str(&cookie).map_err(failed)?);
    response.headers_mut().insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    Ok(response)
}

/// Where a request really comes from. Something in between on this computer, such
/// as Tailscale, adds the address at the end. From elsewhere that could be made up.
fn client(from: SocketAddr, headers: &HeaderMap) -> IpAddr {
    let last = || {
        headers.get_all("x-forwarded-for").iter().next_back()?.to_str().ok()?.rsplit(',').next()?.trim().parse().ok()
    };
    if from.ip().is_loopback() { last().unwrap_or(from.ip()) } else { from.ip() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_address_is_only_believed_from_this_computer() {
        let mut headers = HeaderMap::new();
        headers.insert("x-forwarded-for", HeaderValue::from_static("1.1.1.1, 100.1.2.3"));
        let address = |from: &str| client(from.parse().unwrap(), &headers).to_string();
        assert_eq!(address("127.0.0.1:5000"), "100.1.2.3");
        assert_eq!(address("192.168.1.7:5000"), "192.168.1.7");
        assert_eq!(client("127.0.0.1:1".parse().unwrap(), &HeaderMap::new()).to_string(), "127.0.0.1");
    }
}
