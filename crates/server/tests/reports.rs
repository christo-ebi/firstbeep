//! Reports on tests, with a real server, recorder and script.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    reason = "a test may stop at the first surprise"
)]

mod bench;

use bench::Bench;
use firstbeep_core::run::TestLine;
use firstbeep_link::RecordKind;
use firstbeep_link::web::FromScreen;

const SCRIPT: &str = r#"
def test_good():
    "TST-REQ-0001: it says <b>hello</b>"
    log("hello")

def test_bad():
    "TST-REQ-0002: it fails"
    fail("The lamp is off")
"#;

/// Runs a test to its end, and returns the number of its first record.
fn run(screen: &mut bench::Screen, test: &str) -> u64 {
    screen.tell(&FromScreen::RunTest { tag: 5, at: 0, file: "a.star".into(), test: test.into() });
    let line = |r: &firstbeep_link::Record| (r.kind == RecordKind::Test).then(|| TestLine::read(&r.bytes)).flatten();
    let records = screen.records_until(|r| matches!(line(r), Some(TestLine::Ended { .. })));
    records.iter().find(|r| matches!(line(r), Some(TestLine::Started { .. }))).unwrap().id
}

#[test]
fn a_report_is_shown_and_cannot_run_anything() {
    let bench = Bench::new("reports");
    std::fs::create_dir(bench.folder.join("tests")).unwrap();
    std::fs::write(bench.folder.join("tests/a.star"), SCRIPT).unwrap();
    let (mut screen, welcome) = bench.join("", 0);
    screen.state_where(|state| state.is_recording);
    let good = run(&mut screen, "test_good");
    let bad = run(&mut screen, "test_bad");
    let address = format!("/recordings/{}/report.html", welcome.session);
    let page = |query: String| {
        // Also for those who can only look, like the tables.
        let (head, body) = bench.get(&format!("{address}{query}"), "X-Forwarded-For: 100.1.2.3\r\n");
        (head.to_lowercase(), String::from_utf8(body).unwrap())
    };

    let (head, all) = page(String::new());
    assert!(head.contains(" 200 ") && head.contains("content-type: text/html"), "{head} {all}");
    assert!(head.contains("content-security-policy: default-src 'none'; style-src 'unsafe-inline'"), "{head}");
    let stem = welcome.session.trim_end_matches(".db").to_lowercase();
    assert!(head.contains(&format!("inline; filename=\"{stem}-report.html\"")), "{head}");
    assert!(head.contains("nosniff") && head.contains("no-store"), "{head}");
    assert!(all.contains("1 of 2 passed, 1 failed") && all.contains("The lamp is off"), "{all}");
    assert!(all.contains("&lt;b&gt;hello") && !all.contains("<b>hello"));

    let (head, one) = page(format!("?run={good}"));
    assert!(head.contains(&format!("-run-{good}-report.html")), "{head}");
    assert!(one.contains("TST-REQ-0001") && !one.contains("TST-REQ-0002"), "{one}");
    assert!(page(format!("?run={bad}")).1.contains("TST-REQ-0002"));
    let (head, why) = page("?run=999999".into());
    assert!(head.contains(" 409 ") && why.contains("There is no test") && head.contains("text/plain"), "{head} {why}");
    for (query, code) in [("?run=x", " 400 "), ("?run=1%20--mission", " 400 ")] {
        assert!(page(query.into()).0.contains(code), "{query}");
    }
    assert!(bench.get("/recordings/none.db/report.html", "").0.contains(" 404 "));
    let left = std::fs::read_dir(&bench.folder).unwrap().map(|file| file.unwrap().file_name().into_string().unwrap());
    assert!(left.into_iter().all(|name| !name.contains("firstbeep-tmp")));
}
