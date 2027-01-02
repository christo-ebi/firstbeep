//! The web page, and all addresses. What needs a sign-in is decided here.

use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::{self, Write};
use std::net::SocketAddr;
use std::path::Path;
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use axum::Router;
use axum::body::Bytes;
use axum::extract::{ConnectInfo, State, WebSocketUpgrade};
use axum::http::{HeaderMap, HeaderName, HeaderValue, StatusCode, Uri, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::serve::ListenerExt;
use brotli::enc::BrotliEncoderParams;
use firstbeep_link::paths;
use flate2::Compression;
use flate2::write::GzEncoder;
use tokio::sync::Semaphore;

use crate::access::{self, Access};
use crate::answers::Problem;
use crate::control::device_name;
use crate::hub::Hub;
use crate::options::Options;
use crate::screen::Guest;
use crate::{mission_folder, recordings, screen};

/// Largest message from a screen. Commands are small.
const LONGEST: usize = 256 * 1024;

/// The files of the web page, held in memory.
pub struct Page {
    files: HashMap<String, File>,
}

struct File {
    kind: &'static str,
    /// Changes with the contents, so that a browser need not load them again.
    tag: HeaderValue,
    plain: Bytes,
    packed: Bytes,
    /// Smaller still. It takes seconds, so it is there a while after the start.
    best: Arc<OnceLock<Bytes>>,
}

impl Page {
    pub fn load(folder: &Path) -> io::Result<Page> {
        let mut files = HashMap::new();
        read_folder(folder, "", &mut files)?;
        if files.contains_key("/index.html") {
            Ok(Page { files })
        } else {
            Err(io::Error::other("there is no index.html. Build the page with trunk first"))
        }
    }

    /// The file for an address. The app has addresses of its own, for which it
    /// is loaded as a whole.
    fn find(&self, path: &str) -> Option<(&File, bool)> {
        let is_name = path.rsplit('/').next().is_some_and(|name| name.contains('.'));
        match self.files.get(path) {
            Some(file) => Some((file, path != "/index.html")),
            // A missing file must not turn into a page.
            None if is_name => None,
            None => self.files.get("/index.html").map(|file| (file, false)),
        }
    }
}

/// Packs the files as small as possible, on a thread of its own.
fn pack_best(page: &Page) {
    // Fonts are packed already. A development build is huge, and never sent far.
    let is_worth_it = |file: &&File| file.kind != "font/woff2" && file.plain.len() < 16 * 1024 * 1024;
    let files = page.files.values().filter(is_worth_it);
    let files: Vec<_> = files.map(|file| (file.plain.clone(), file.best.clone())).collect();
    let work = move || {
        for (plain, best) in files {
            let (mut packed, options) = (vec![], BrotliEncoderParams { quality: 10, lgwin: 22, ..Default::default() });
            if brotli::BrotliCompress(&mut &*plain, &mut packed, &options).is_ok() {
                let _ = best.set(packed.into());
            }
        }
    };
    let started = std::thread::Builder::new().name("pack".into()).spawn(work);
    if let Err(problem) = started {
        println!("The page stays larger than it could be: {problem}");
    }
}

fn read_folder(folder: &Path, prefix: &str, files: &mut HashMap<String, File>) -> io::Result<()> {
    for entry in std::fs::read_dir(folder)? {
        let entry = entry?;
        let name = format!("{prefix}/{}", entry.file_name().to_string_lossy());
        if entry.file_type()?.is_dir() {
            read_folder(&entry.path(), &name, files)?;
            continue;
        }
        let plain = std::fs::read(entry.path())?;
        let mut packer = GzEncoder::new(vec![], Compression::best());
        packer.write_all(&plain)?;
        let mut hasher = DefaultHasher::new();
        plain.hash(&mut hasher);
        let tag = HeaderValue::from_str(&format!("\"{:x}\"", hasher.finish())).map_err(io::Error::other)?;
        let (packed, best) = (packer.finish()?.into(), Arc::default());
        let file = File { kind: kind_of(&name), tag, packed, plain: plain.into(), best };
        files.insert(name, file);
    }
    Ok(())
}

fn kind_of(name: &str) -> &'static str {
    match name.rsplit('.').next() {
        Some("html") => "text/html; charset=utf-8",
        Some("js") => "text/javascript",
        Some("css") => "text/css",
        Some("wasm") => "application/wasm",
        Some("woff2") => "font/woff2",
        _ => "application/octet-stream",
    }
}

#[derive(Clone)]
pub struct Shared {
    pub hub: Arc<Hub>,
    page: Arc<Page>,
    pub access: Arc<Access>,
    /// Held while a recording is copied or made into tables, which keeps the
    /// disk busy.
    pub copying: Arc<Semaphore>,
}

pub async fn serve(hub: Arc<Hub>, page: Page, options: &Options, recorder_socket: &Path) -> Result<(), String> {
    let listen = options.listen;
    let door = tokio::net::TcpListener::bind(listen).await.map_err(|e| format!("{listen}: {e}"))?;
    let address = door.local_addr().map_err(|e| e.to_string())?;
    let users = options.users.clone().unwrap_or_else(paths::users);
    let token = paths::server_token(recorder_socket, address.port());
    let access = Access::open(&users, &token, address.port(), options.lets_others_command)?;
    hub.control.keep_in(users.with_file_name(format!("control-{}", address.port())));
    check_control(&hub, &access);
    println!("Open http://{address}");
    let (ticking, checking) = (hub.clone(), access.clone());
    tokio::spawn(async move {
        let mut second = tokio::time::interval(Duration::from_secs(1));
        loop {
            second.tick().await;
            ticking.tick();
            check_control(&ticking, &checking);
        }
    });
    pack_best(&page);
    let shared = Shared { hub, page: Arc::new(page), access, copying: Arc::new(Semaphore::new(1)) };
    let router = Router::new()
        .route("/link", get(open_link))
        .route("/tests.txt", get(tests))
        .route("/bench", post(mission_folder::change_bench))
        .route("/runsheets.txt", get(mission_folder::runsheets))
        .route("/runsheets/{file}", post(mission_folder::save_runsheet).delete(mission_folder::delete_runsheet))
        .merge(recordings::routes())
        // Everything above needs someone who may be here.
        .route_layer(axum::middleware::from_fn_with_state(shared.clone(), access::guard))
        .merge(access::routes())
        .fallback(file)
        .with_state(shared);
    // Otherwise the system keeps small messages back, up to 40 ms, to put them together.
    let door = door.tap_io(|connection| {
        let _ = connection.set_nodelay(true);
    });
    let service = router.into_make_service_with_connect_info::<SocketAddr>();
    axum::serve(door, service).with_graceful_shutdown(stop()).await.map_err(|e| e.to_string())
}

/// A user who has control can be removed, or get another role.
fn check_control(hub: &Arc<Hub>, access: &Access) {
    // If the users cannot be read, nobody gets in and nothing changes.
    if let Ok(users) = access.commanders() {
        let is_of =
            |key: &str| users.as_ref().map_or(key.starts_with("device:"), |users| users.iter().any(|u| u == key));
        hub.check_control(users.is_some(), is_of);
    }
}

/// Ends when the program is told to stop.
async fn stop() {
    let _ = tokio::signal::ctrl_c().await;
    // Screens stay connected for as long as they can, so do not wait for them.
    std::process::exit(0);
}

async fn open_link(
    State(shared): State<Shared>,
    ConnectInfo(from): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    socket: WebSocketUpgrade,
) -> Response {
    if !is_our_page(&headers) {
        return (StatusCode::FORBIDDEN, "Another web page tried to connect").into_response();
    }
    let visitor = match shared.access.who(from, &headers) {
        Ok(visitor) => visitor,
        Err(closed) => return Problem::from(closed).into_response(),
    };
    // The first user may have been added just now.
    check_control(&shared.hub, &shared.access);
    let browser = headers.get(header::USER_AGENT).and_then(|value| value.to_str().ok()).unwrap_or_default();
    let guest = Guest { access: shared.access.clone(), visitor, device: device_name(browser) };
    let hub = shared.hub.clone();
    socket.max_message_size(LONGEST).on_upgrade(move |socket| screen::talk(socket, hub, guest))
}

/// Browsers let any web page connect to any server, but say which page it is.
/// Without this check, a page that is open elsewhere could send commands.
pub fn is_our_page(headers: &HeaderMap) -> bool {
    let text = |name: HeaderName| headers.get(name).and_then(|value| value.to_str().ok());
    match (text(header::ORIGIN), text(header::HOST)) {
        (Some(origin), Some(host)) => origin.split_once("://").is_some_and(|(_, from)| from == host),
        // Not a browser.
        (None, _) => true,
        _ => false,
    }
}

/// Whether the screen is on this computer. Something in between, such as
/// Tailscale, connects from here for others, but says so.
///
/// The address in the browser has to be a number or `localhost`. Any web page can
/// make a name of its own lead to this computer, and would pass for ours.
pub fn is_here(from: SocketAddr, headers: &HeaderMap) -> bool {
    let is_passed_on = headers.keys().any(|name| {
        let name = name.as_str();
        name == "forwarded" || name.starts_with("x-forwarded") || name.starts_with("tailscale-") || name == "x-real-ip"
    });
    let is_name = name_of_host(headers).is_some();
    from.ip().is_loopback() && !is_passed_on && !is_name
}

/// The name in the address that the browser has open, unless it is a number or
/// `localhost`.
fn name_of_host(headers: &HeaderMap) -> Option<&str> {
    let host = headers.get(header::HOST)?.to_str().ok()?;
    let name = host.rsplit_once(':').filter(|(_, port)| port.parse::<u16>().is_ok()).map_or(host, |(name, _)| name);
    let is_number = name.trim_matches(['[', ']']).parse::<std::net::IpAddr>().is_ok();
    (name != "localhost" && !is_number).then_some(name)
}

/// Whether a page under this name can only be ours: a number, this computer's own name,
/// or one in a Tailscale network, which nobody else can give away.
pub fn has_trusted_name(headers: &HeaderMap) -> bool {
    let Some(name) = name_of_host(headers) else { return true };
    let own = nix::unistd::gethostname().ok().and_then(|own| own.into_string().ok()).unwrap_or_default();
    let is_own =
        !own.is_empty() && (name.eq_ignore_ascii_case(&own) || name.eq_ignore_ascii_case(&format!("{own}.local")));
    // Names under `localhost` never leave the computer.
    is_own || [".ts.net", ".localhost"].iter().any(|end| name.to_ascii_lowercase().ends_with(end))
}

/// The test scripts, as `firstbeep-script --list` writes them.
async fn tests(State(shared): State<Shared>) -> Response {
    let hub = shared.hub.clone();
    match tokio::task::spawn_blocking(move || hub.tests.list()).await {
        Ok(Ok(text)) => text.into_response(),
        Ok(Err(problem)) => (StatusCode::INTERNAL_SERVER_ERROR, problem).into_response(),
        Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}

async fn file(State(shared): State<Shared>, headers: HeaderMap, address: Uri) -> Response {
    let Some((file, is_fixed)) = shared.page.find(address.path()) else {
        return (StatusCode::NOT_FOUND, "There is no such file").into_response();
    };
    // Names of files change with their contents. That of the page does not.
    let keep = if is_fixed { "public, max-age=31536000, immutable" } else { "no-cache" };
    if headers.get(header::IF_NONE_MATCH) == Some(&file.tag) {
        let known = [(header::ETAG, file.tag.clone()), (header::CACHE_CONTROL, HeaderValue::from_static(keep))];
        return (StatusCode::NOT_MODIFIED, known).into_response();
    }
    let accepted = headers.get(header::ACCEPT_ENCODING).and_then(|v| v.to_str().ok()).unwrap_or_default();
    let takes = |name| accepted.split(',').any(|one| one.split(';').next().is_some_and(|one| one.trim() == name));
    let (body, packing) = match file.best.get() {
        Some(best) if takes("br") => (best, Some("br")),
        _ if takes("gzip") => (&file.packed, Some("gzip")),
        _ => (&file.plain, None),
    };
    let mut response = body.clone().into_response();
    let set = response.headers_mut();
    set.insert(header::ETAG, file.tag.clone());
    set.insert(header::CONTENT_TYPE, HeaderValue::from_static(file.kind));
    set.insert(header::VARY, HeaderValue::from_static("accept-encoding"));
    if let Some(packing) = packing {
        set.insert(header::CONTENT_ENCODING, HeaderValue::from_static(packing));
    }
    set.insert(header::CACHE_CONTROL, HeaderValue::from_static(keep));
    set.insert(header::X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
    set.insert(header::X_FRAME_OPTIONS, HeaderValue::from_static("DENY"));
    response
}

#[cfg(test)]
mod tests {
    use super::*;

    fn headers(list: &[(&'static str, &'static str)]) -> HeaderMap {
        list.iter().map(|(name, value)| (HeaderName::from_static(name), HeaderValue::from_static(value))).collect()
    }

    #[test]
    fn a_page_under_a_foreign_name_sees_nothing() {
        let is_ok = |host| has_trusted_name(&headers(&[("host", host)]));
        for host in ["127.0.0.1:8090", "[::1]:8090", "192.168.1.5", "localhost", "bench.tail1.ts.net", "a.localhost:80"]
        {
            assert!(is_ok(host), "{host}");
        }
        for host in ["evil.example:8090", "evil.example", "ts.net.evil.example", "localhost.evil.example:8090"] {
            assert!(!is_ok(host), "{host}");
        }
    }

    #[test]
    fn other_pages_are_turned_away() {
        let host = ("host", "127.0.0.1:8090");
        assert!(is_our_page(&headers(&[host, ("origin", "http://127.0.0.1:8090")])));
        for origin in ["http://evil.example", "http://127.0.0.1:8091", "null", "http://127.0.0.1:8090.evil.example"] {
            assert!(!is_our_page(&headers(&[host, ("origin", origin)])), "{origin}");
        }
    }

    #[test]
    fn only_this_computer_counts_as_here() {
        let here: SocketAddr = "127.0.0.1:5000".parse().unwrap();
        assert!(is_here(here, &headers(&[("host", "localhost")])));
        for passed_on in ["x-forwarded-for", "tailscale-user-login", "forwarded"] {
            assert!(!is_here(here, &headers(&[(passed_on, "x")])), "{passed_on}");
        }
        for (host, is_ok) in
            [("127.0.0.1:8090", true), ("[::1]:8090", true), ("localhost:8090", true), ("evil.example:8090", false)]
        {
            assert_eq!(is_here(here, &headers(&[("host", host)])), is_ok, "{host}");
        }
        assert!(!is_here("192.168.1.7:5000".parse().unwrap(), &headers(&[])));
    }
}
