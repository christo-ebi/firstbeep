//! Signing in, with the real programs: who gets in, and who may do what.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    reason = "a test may stop at the first surprise"
)]

mod bench;

use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use bench::{Bench, MISSION, Screen, end, program};
use firstbeep_link::RecordKind;
use firstbeep_link::control::Wish;
use firstbeep_link::web::{FromScreen, ToScreen, VERSION, Welcome};

const PASSWORD: &str = "correct horse";

/// Runs `firstbeep user`, and passes the password as another program would.
fn user(bench: &Bench, words: &[&str], password: &str) -> Result<String, String> {
    let mut child = Command::new(program("firstbeep"))
        .arg("user")
        .args(words)
        .arg("--users")
        .arg(bench.folder.join("users.kdl"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    // It may end without asking for one.
    let _ = child.stdin.take().unwrap().write_all(format!("{password}\n").as_bytes());
    let output = child.wait_with_output().unwrap();
    let text = |bytes| String::from_utf8(bytes).unwrap();
    if output.status.success() { Ok(text(output.stdout)) } else { Err(text(output.stderr)) }
}

fn add(bench: &Bench, name: &str, role: &str) {
    user(bench, &["add", name, "--role", role], PASSWORD).unwrap();
}

/// A bench with someone in each role.
fn staffed(name: &str) -> Bench {
    let bench = Bench::new(name);
    // Sent once at the start.
    bench.receive_command();
    bench.join("", 0);
    [("vera", "viewer"), ("otto", "operator"), ("ada", "admin")]
        .iter()
        .for_each(|(name, role)| add(&bench, name, role));
    bench
}

fn code(head: &str) -> u16 {
    head.split(' ').nth(1).unwrap().parse().unwrap()
}

/// The code of the answer, all headers and the text.
fn sign_in_with(bench: &Bench, name: &str, password: &str, extra: &str) -> (u16, String, String) {
    let (head, body) = bench.request("POST", "/sign-in", extra, format!("{name}\n{password}").as_bytes());
    (code(&head), head, String::from_utf8(body).unwrap())
}

fn cookie_of(head: &str) -> String {
    let line = head.lines().find_map(|line| line.strip_prefix("set-cookie: ")).expect("a cookie");
    line.split(';').next().unwrap().into()
}

/// Signs in and returns the cookie.
fn sign_in(bench: &Bench, name: &str) -> String {
    let (code, head, text) = sign_in_with(bench, name, PASSWORD, "");
    assert_eq!(code, 204, "{text}");
    cookie_of(&head)
}

fn ask(bench: &Bench, method: &str, path: &str, cookie: &str, body: &str) -> u16 {
    code(&bench.request(method, path, &format!("Cookie: {cookie}\r\n"), body.as_bytes()).0)
}

fn join(bench: &Bench, headers: &[(&'static str, &str)]) -> (Screen, Welcome) {
    let mut screen = bench.connect(headers).unwrap();
    screen.tell(&FromScreen::Join { version: VERSION, session: String::new(), after: 0 });
    match screen.next() {
        Some(ToScreen::Welcome(welcome)) => (screen, welcome),
        other => panic!("{other:?}"),
    }
}

fn is_turned_away(bench: &Bench, headers: &[(&'static str, &str)], expected: u16) -> bool {
    matches!(bench.connect(headers), Err(tungstenite::Error::Http(answer)) if answer.status() == expected)
}

fn answer(screen: &mut Screen, wanted: u64) -> Result<Vec<u8>, String> {
    loop {
        if let ToScreen::Answer { tag, result } = screen.next().expect("still connected")
            && tag == wanted
        {
            return result;
        }
    }
}

/// The connection ends soon, not only at some time.
fn is_cut_off(mut screen: Screen) -> bool {
    let begin = Instant::now();
    while screen.next().is_some() {
        if begin.elapsed() > Duration::from_secs(4) {
            return false;
        }
    }
    true
}

#[test]
fn without_users_everything_is_as_before() {
    let bench = Bench::new("open");
    bench.receive_command();
    let (_, welcome) = bench.join("", 0);
    assert!(welcome.can_command && welcome.user.is_empty() && welcome.role.is_empty());
    let (_, phone) = join(&bench, &[("x-forwarded-for", "100.1.2.3")]);
    assert!(!phone.can_command);
    assert_eq!(bench.get("/sign-in", "").1, b"open");
    assert_eq!(ask(&bench, "POST", "/bench", "", "show \"EPS\" \"BUS_V\"\n"), 204);
    let (head, _) = bench.request("POST", "/bench", "X-Forwarded-For: 100.1.2.3\r\n", b"show \"EPS\" \"BUS_V\"\n");
    assert_eq!(code(&head), 403);
    let facts = String::from_utf8(bench.get("/recordings.txt", "").1).unwrap();
    assert!(facts.contains("can-change\t1") && facts.contains("can-move\t1"), "{facts}");
}

#[test]
fn with_users_nothing_but_the_page_is_there_for_strangers() {
    let bench = staffed("strangers");
    let session = std::fs::read_dir(&bench.folder).unwrap().filter_map(|f| f.unwrap().file_name().into_string().ok());
    let session = session.into_iter().find(|name| name.ends_with(".db")).unwrap();
    for path in ["/", "/index.html", "/app-1.js", "/sign-in"] {
        assert_eq!(code(&bench.get(path, "").0), 200, "{path}");
    }
    assert_eq!(bench.get("/sign-in", "").1, b"needed");
    for (method, path) in [
        ("GET", "/recordings.txt".to_string()),
        ("GET", "/tests.txt".into()),
        ("GET", "/runsheets.txt".into()),
        ("GET", format!("/recordings/{session}")),
        ("GET", format!("/recordings/{session}/values.csv")),
        ("GET", format!("/recordings/{session}/report.html")),
        ("DELETE", format!("/recordings/{session}")),
        ("POST", format!("/recordings/{session}/title")),
        ("POST", "/recordings/start".into()),
        ("POST", "/recordings/stop".into()),
        ("POST", "/recordings/folder".into()),
        ("POST", "/recordings/import".into()),
        ("POST", "/bench".into()),
        ("POST", "/runsheets/a.txt".into()),
        ("DELETE", "/runsheets/a.txt".into()),
    ] {
        for cookie in ["", &format!("firstbeep-{}=0123", bench.web_port)] {
            assert_eq!(ask(&bench, method, &path, cookie, "x"), 401, "{method} {path}");
        }
    }
    assert!(is_turned_away(&bench, &[], 401));
}

/// Name, role, may command, may manage recordings.
const STAFF: [(&str, &str, bool, bool); 3] =
    [("vera", "viewer", false, false), ("otto", "operator", true, false), ("ada", "admin", true, true)];

#[test]
fn each_role_may_command_or_not() {
    let mut bench = staffed("commands");
    // Commands from everywhere, which means nothing any more.
    bench.extra = vec!["--allow-remote-commands".into()];
    end(&mut bench.server);
    bench.start_server();
    bench.receive_command();
    for (name, role, may_command, _) in STAFF {
        let cookie = sign_in(&bench, name);
        assert_eq!(bench.get("/sign-in", &format!("Cookie: {cookie}\r\n")).1, b"in");
        let (mut screen, welcome) = join(&bench, &[("cookie", &cookie), ("x-forwarded-for", "100.1.2.3")]);
        // The operator has got control with the first command. The admin takes it from there.
        assert_eq!((welcome.user.as_str(), welcome.role.as_str()), (name, role));
        assert_eq!((welcome.can_command, welcome.can_take), (name == "otto", name == "ada"));
        if welcome.can_take {
            screen.tell(&FromScreen::Control { tag: 0, wish: Wish::Take });
        }
        screen.tell(&FromScreen::Command { tag: 1, at: 0, line: "EPS.PING".into() });
        let sent = answer(&mut screen, 1);
        assert_eq!(sent.is_ok(), may_command, "{sent:?}");
        if let Ok(packet) = &sent {
            assert_eq!(bench.receive_command(), *packet);
        }
        screen.tell(&FromScreen::Raw { tag: 2, at: 0, bytes: sent.unwrap_or_default() });
        let sent = answer(&mut screen, 2);
        assert_eq!(sent.is_ok(), may_command, "{sent:?}");
        if may_command {
            bench.receive_command();
        }
        // Nonsense, which is only looked at if one may ask at all.
        screen.tell(&FromScreen::Act { tag: 3, at: 0, action: "?".into() });
        assert_eq!(answer(&mut screen, 3).unwrap_err().contains("may not"), !may_command);
        screen.tell(&FromScreen::RunTest { tag: 4, at: 0, file: "../x".into(), test: "y".into() });
        if !may_command {
            assert!(answer(&mut screen, 4).unwrap_err().contains("signed in as viewer"));
        }
        screen.tell(&FromScreen::StartLink);
        if may_command {
            assert_eq!(bench.receive_command()[..2], [0x18, 0x80]);
        }
        // One that is refused has no answer. The next screen would see it.
        let note = format!("EPS\nfrom {name}").into_bytes();
        screen.tell(&FromScreen::Note { bytes: note.clone() });
        screen.tell(&FromScreen::Command { tag: 5, at: 0, line: "EPS.NOTHING".into() });
        if may_command {
            let records = screen.records_after_answers(|record| record.bytes == note);
            assert!(!records.iter().any(|record| record.bytes == b"EPS\nfrom vera"));
        } else {
            assert!(answer(&mut screen, 5).is_err(), "the note before it was looked at");
        }
    }
}

#[test]
fn each_role_may_change_what_it_should() {
    let bench = staffed("changes");
    for (name, _, may_command, may_manage) in STAFF {
        let cookie = sign_in(&bench, name);
        let (_, welcome) = join(&bench, &[("cookie", &cookie)]);
        let allowed = |may: bool| if may { 204 } else { 403 };
        let ask = |method: &str, path: &str, body: &str| ask(&bench, method, path, &cookie, body);
        for path in ["/recordings.txt", "/runsheets.txt", &format!("/recordings/{}", welcome.session)] {
            assert_eq!(ask("GET", path, ""), 200, "{name} {path}");
        }
        assert_eq!(ask("POST", "/bench", "show \"EPS\" \"BUS_V\"\n"), allowed(may_command));
        let sheet = format!("/runsheets/{name}.txt");
        assert_eq!(ask("POST", &sheet, "\u{1e}wait 1s\n"), allowed(may_command));
        assert_eq!(ask("DELETE", &sheet, "wait 1s\n"), allowed(may_command));

        // The other codes come from what is asked for, after it was allowed.
        let or_refused = |code: u16| if may_manage { code } else { 403 };
        assert_eq!(ask("POST", &format!("/recordings/{}/title", welcome.session), "Mine"), or_refused(204));
        assert_eq!(ask("POST", "/recordings/import", "x"), or_refused(409));
        assert_eq!(ask("DELETE", "/recordings/none.db", ""), or_refused(404));
        assert_eq!(ask("POST", "/recordings/folder", "nowhere"), or_refused(409));
        assert_eq!(ask("POST", "/recordings/stop", ""), or_refused(204));
        // Recordings are named by the second.
        std::thread::sleep(Duration::from_millis(1_100));
        assert_eq!(ask("POST", "/recordings/start", ""), or_refused(204));
        // Even an admin does this only on the computer that records.
        let far = format!("Cookie: {cookie}\r\nX-Forwarded-For: 100.1.2.3\r\n");
        assert_eq!(code(&bench.request("POST", "/recordings/folder", &far, b"/tmp").0), 403);
        let facts = String::from_utf8(bench.get("/recordings.txt", &format!("Cookie: {cookie}\r\n")).1).unwrap();
        assert!(facts.contains(&format!("can-change\t{}", u8::from(may_manage))), "{facts}");
    }
}

#[test]
fn another_way_to_write_an_address_opens_nothing() {
    let bench = staffed("addresses");
    for path in ["//recordings.txt", "/./recordings.txt", "/recordings.txt/", "/%72ecordings.txt", "/RECORDINGS.txt"] {
        let (head, body) = bench.get(path, "");
        assert!(code(&head) != 200 || !String::from_utf8_lossy(&body).contains("can-change"), "{path}: {head}");
    }
}

#[test]
fn the_recording_says_who_did_it() {
    let bench = staffed("who");
    let cookie = sign_in(&bench, "otto");
    let (mut screen, _) = join(&bench, &[("cookie", &cookie)]);
    screen.tell(&FromScreen::Command { tag: 1, at: 0, line: "EPS.PING".into() });
    screen.tell(&FromScreen::Note { bytes: b"EPS\nhello".to_vec() });
    let records = screen.records_after_answers(|record| record.bytes == b"EPS\nhello");
    for kind in [RecordKind::Command, RecordKind::Note] {
        let position = records.iter().rposition(|record| record.kind == kind).unwrap();
        let by = &records[position - 1];
        assert_eq!((by.kind, by.bytes.as_slice()), (RecordKind::By, &b"otto"[..]), "just before the {kind:?}");
    }
    // A queue is signed with who started it.
    let action = firstbeep_core::run::Action::StartQueue { text: "EPS.PING; wait 1s".into(), subsystem: String::new() };
    screen.tell(&FromScreen::Act { tag: 2, at: 0, action: action.to_text() });
    let records = screen.records_after_answers(|record| record.kind == RecordKind::Command);
    let by = records.iter().rfind(|record| record.kind == RecordKind::By).unwrap();
    assert!(by.bytes.starts_with(b"otto, "), "{by:?}");
}

#[test]
fn the_cookie_is_well_guarded() {
    let bench = staffed("cookie");
    let (_, head, _) = sign_in_with(&bench, "vera", PASSWORD, "");
    let line = head.lines().find(|line| line.starts_with("set-cookie")).unwrap();
    for part in ["HttpOnly", "SameSite=Strict", "Path=/"] {
        assert!(line.contains(part), "{line}");
    }
    assert!(!line.contains("Secure"));
    let token = cookie_of(&head).split_once('=').unwrap().1.to_string();
    assert_eq!(token.len(), 64);
    let (_, head, _) = sign_in_with(&bench, "vera", PASSWORD, "X-Forwarded-Proto: https\r\n");
    assert!(head.contains("; Secure"), "{head}");
    for (file, mode) in [("users.kdl", 0o600), ("users.sessions", 0o600)] {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(bench.folder.join(file).metadata().unwrap().permissions().mode() & 0o777, mode, "{file}");
        assert!(!std::fs::read_to_string(bench.folder.join(file)).unwrap().contains(&token));
    }
}

#[test]
fn wrong_passwords_are_refused_and_soon_have_to_wait() {
    let bench = staffed("guess");
    // From an address of its own each time, so that only the name counts.
    let from = |i: usize| format!("X-Forwarded-For: 100.1.2.{i}\r\n");
    let unknown = sign_in_with(&bench, "nobody", "wrong password", &from(1));
    for i in 0..5 {
        let (code, head, text) = sign_in_with(&bench, "vera", "wrong password", &from(i));
        assert_eq!((code, &text), (401, &unknown.2), "the same as for a name that does not exist");
        assert!(!head.contains("set-cookie"));
    }
    // Now not even the right one is taken.
    let (code, _, text) = sign_in_with(&bench, "vera", PASSWORD, &from(9));
    assert!(code == 429 && text.contains("Try again in"), "{text}");
    sign_in(&bench, "otto");
    // One address with many names.
    let codes: Vec<u16> =
        (0..21).map(|i| sign_in_with(&bench, &format!("user{i}"), "wrong password", &from(50)).0).collect();
    assert_eq!(codes.iter().filter(|code| **code == 401).count(), 20, "{codes:?}");
    assert_eq!(codes.last(), Some(&429));
    assert_eq!(sign_in_with(&bench, "ada", PASSWORD, &from(50)).0, 429);
    assert_eq!(sign_in_with(&bench, "ada", PASSWORD, &from(51)).0, 204);
    assert_eq!(code_of_body(&bench, b"no second line"), 401);
    assert_eq!(code_of_body(&bench, &vec![b'x'; 100_000]), 413);
}

fn code_of_body(bench: &Bench, body: &[u8]) -> u16 {
    code(&bench.request("POST", "/sign-in", "", body).0)
}

#[test]
fn a_restart_signs_nobody_out() {
    let mut bench = staffed("restart");
    let (vera, otto) = (sign_in(&bench, "vera"), sign_in(&bench, "otto"));
    assert_eq!(ask(&bench, "POST", "/sign-out", &otto, ""), 204);
    end(&mut bench.server);
    // Noticed although the server does not run.
    let ada = {
        bench.start_server();
        let ada = sign_in(&bench, "ada");
        end(&mut bench.server);
        user(&bench, &["password", "ada"], "another horse").unwrap();
        ada
    };
    bench.start_server();
    assert_eq!(ask(&bench, "GET", "/recordings.txt", &vera, ""), 200);
    assert_eq!(ask(&bench, "GET", "/recordings.txt", &otto, ""), 401, "signed out before");
    assert_eq!(ask(&bench, "GET", "/recordings.txt", &ada, ""), 401, "has another password");
}

#[test]
fn whoever_signs_out_or_is_removed_is_cut_off() {
    let bench = staffed("removed");
    let cookies = ["vera", "otto", "ada"].map(|name| sign_in(&bench, name));
    let screen = |i: usize| join(&bench, &[("cookie", &cookies[i])]).0;
    let (vera, otto, ada) = (screen(0), screen(1), screen(2));
    user(&bench, &["remove", "vera"], "").unwrap();
    assert!(is_cut_off(vera));
    user(&bench, &["password", "otto"], "another horse").unwrap();
    assert!(is_cut_off(otto));
    assert_eq!(ask(&bench, "POST", "/sign-out", &cookies[2], ""), 204);
    assert!(is_cut_off(ada));
    for cookie in &cookies {
        assert_eq!(ask(&bench, "GET", "/recordings.txt", cookie, ""), 401);
        assert!(is_turned_away(&bench, &[("cookie", cookie)], 401));
    }
    // Another role counts at once, also for a page that is open.
    let cookie = sign_in(&bench, "ada");
    let (mut screen, _) = join(&bench, &[("cookie", &cookie)]);
    user(&bench, &["role", "ada", "viewer"], "").unwrap();
    screen.tell(&FromScreen::Command { tag: 1, at: 0, line: "EPS.PING".into() });
    assert!(is_cut_off(screen));
    assert!(!join(&bench, &[("cookie", &cookie)]).1.can_command);
    bench.spacecraft.set_read_timeout(Some(Duration::from_millis(300))).unwrap();
    assert!(bench.spacecraft.recv(&mut [0; 10]).is_err(), "nothing was sent");
}

#[test]
fn the_first_user_shuts_the_door_behind_those_who_are_in() {
    let bench = Bench::new("first");
    let (screen, _) = bench.join("", 0);
    add(&bench, "ada", "admin");
    assert!(is_cut_off(screen) && is_turned_away(&bench, &[], 401));
    // And the last one opens it again.
    user(&bench, &["remove", "ada"], "").unwrap();
    assert!(join(&bench, &[]).1.can_command);
}

#[test]
fn a_broken_users_file_lets_nobody_in() {
    let mut bench = staffed("broken");
    let cookie = sign_in(&bench, "ada");
    let (screen, _) = join(&bench, &[("cookie", &cookie)]);
    let file = bench.folder.join("users.kdl");
    let good = std::fs::read_to_string(&file).unwrap();
    std::fs::write(&file, good.replace("role=", "rolle=")).unwrap();
    assert!(is_cut_off(screen));
    for _ in 0..2 {
        assert_eq!(ask(&bench, "GET", "/recordings.txt", &cookie, ""), 503);
        assert!(is_turned_away(&bench, &[], 503) && is_turned_away(&bench, &[("cookie", &cookie)], 503));
        assert_eq!(sign_in_with(&bench, "ada", PASSWORD, "").0, 503);
        let told = String::from_utf8(bench.get("/sign-in", "").1).unwrap();
        assert!(told.starts_with("broken\n") && told.contains("Nobody can sign in"), "{told}");
        // The page itself can still tell.
        assert_eq!(code(&bench.get("/", "").0), 200);
        // The same after a restart.
        end(&mut bench.server);
        bench.start_server();
    }
    assert!(user(&bench, &["list"], "").is_err(), "and the command says so too");
    std::fs::write(&file, good).unwrap();
    assert_eq!(ask(&bench, "GET", "/recordings.txt", &cookie, ""), 200);
}

#[test]
fn other_pages_are_turned_away_even_from_someone_who_has_signed_in() {
    let bench = staffed("origin");
    let cookie = sign_in(&bench, "ada");
    let evil = "http://evil.example";
    assert!(is_turned_away(&bench, &[("cookie", &cookie), ("origin", evil)], 403));
    let headers = format!("Cookie: {cookie}\r\nOrigin: {evil}\r\n");
    for (method, path) in
        [("POST", "/bench"), ("POST", "/recordings/stop"), ("DELETE", "/recordings/x.db"), ("POST", "/sign-out")]
    {
        assert_eq!(code(&bench.request(method, path, &headers, b"").0), 403, "{path}");
    }
    assert_eq!(sign_in_with(&bench, "ada", PASSWORD, &format!("Origin: {evil}\r\n")).0, 403);
    assert_eq!(ask(&bench, "GET", "/recordings.txt", &cookie, ""), 200, "still signed in");
}

#[test]
fn the_firstbeep_command_runs_tests_without_a_password() {
    let mut bench = staffed("command");
    let tests = bench.folder.join("tests");
    std::fs::create_dir_all(&tests).unwrap();
    std::fs::write(tests.join("a.star"), "def test_ping():\n    log(\"hello\")\n").unwrap();
    end(&mut bench.server);
    bench.start_server();
    // Where the command looks for the token.
    std::os::unix::fs::symlink(&bench.folder, bench.folder.join("firstbeep")).unwrap();
    let run = |runtime: &PathBuf| {
        let mut command = Command::new(program("firstbeep"));
        command.args(["test", "--server", &format!("127.0.0.1:{}", bench.web_port)]).env("XDG_RUNTIME_DIR", runtime);
        let output = command.output().unwrap();
        String::from_utf8_lossy(&[output.stdout, output.stderr].concat()).into_owned()
    };
    let said = run(&bench.folder);
    assert!(said.contains("1 of 1 passed"), "{said}");
    let said = run(&bench.folder.join("elsewhere"));
    assert!(said.contains("Sign in first"), "{said}");
    assert_eq!(std::fs::read_to_string(bench.folder.join("mission.kdl")).unwrap(), MISSION);
}

#[test]
fn the_user_command_says_what_it_does() {
    let bench = Bench::new("tool");
    assert!(user(&bench, &["list"], "").unwrap().contains("no users"));
    let first = user(&bench, &["add", "vera", "--role", "viewer"], PASSWORD).unwrap();
    assert!(first.contains("everyone has to sign in") && first.contains("Nobody is an admin"), "{first}");
    assert!(user(&bench, &["add", "vera", "--role", "admin"], PASSWORD).unwrap_err().contains("already"));
    assert!(user(&bench, &["add", "otto", "--role", "admin"], "short").unwrap_err().contains("10 characters"));
    assert!(user(&bench, &["role", "vera", "boss"], "").unwrap_err().contains("no role"));
    user(&bench, &["role", "vera", "admin"], "").unwrap();
    assert_eq!(user(&bench, &["list"], "").unwrap(), "admin     vera\n");
    assert!(user(&bench, &["remove", "otto"], "").unwrap_err().contains("no user"));
    assert!(user(&bench, &["remove", "vera"], "").unwrap().contains("nobody has to sign in"));
}
