//! What the mission file reader accepts, and how it explains mistakes.
#![allow(clippy::unwrap_used, clippy::indexing_slicing, reason = "a test may stop at the first surprise")]

use firstbeep_core::language::parse;
use firstbeep_core::mission::file::load;
use firstbeep_core::mission::messages::{command_key, failure_text, report_key};
use firstbeep_core::mission::{Command, Param, Report, capabilities, install, mission, packets};
use firstbeep_core::proto::{CommandPacket, Standard, TelemetryPacket};
use firstbeep_core::wire;
use proptest::prelude::*;

const DEMO: &str = include_str!("../../../missions/demo/mission.kdl");

/// A small spacecraft that uses most of what a file can say.
const SMALL: &str = r#"
mission "Bench" standard="pus" {
    about "A bench with one box"; pus report-id-bytes=1 { time "cuc" coarse=4 fine=0 epoch="2020-01-01"; }
    link "udp" ip="192.168.1.10" tm-port=1235 tc-port=1234 { on-start raw="18 80 C0 00"; }
}
subsystem "EPS" name="Power" {
    app "PCU" apid=0x101 {
        param "BUS_V" type="u16" scale=0.001 unit="V" { warning 24 32; alarm 22 33.6; }
        param "SWITCHES" type="u4" { states OFF=0 ON=9; }
        param "ERRORS" type="u4"
        param "TEMP" type="i16" byte-order="little" { alarm high=60; }
        report 1 name="Housekeeping" { values "BUS_V" "SWITCHES" "ERRORS"; skip 1; values "TEMP"; }
        event 3 "Undervoltage" shows="BUS_V"
        command "SET_HEATER" function=1 critical=#true {
            arg "state" type="u8" { choice OFF=0 ON=5; }
            arg "limit" type="i16" scale=0.1 default="2.5" unit="A" { range -10 10; }
            arg "name" type="text" bytes=4
        }
        command "DUMP" service=6 type=5
    }
}
"#;

fn problems(text: &str) -> Vec<String> {
    load(text).err().unwrap_or_default().iter().map(ToString::to_string).collect()
}

/// The small mission with one part of it replaced.
fn changed(from: &str, to: &str) -> Vec<String> {
    assert_eq!(SMALL.matches(from).count(), 1, "{from}");
    problems(&SMALL.replace(from, to))
}

#[test]
fn whole_numbers_keep_all_their_digits() {
    let big = SMALL.replace(
        "command \"DUMP\"",
        "command \"BIG\" function=9 { arg \"u\" type=\"u64\"; arg \"i\" type=\"i64\"; }; command \"DUMP\"",
    );
    install(load(&big).unwrap());
    for (u, i) in [(u64::MAX, i64::MIN), (9_007_199_254_740_993, 2_195_339_552_552_519_092), (0, i64::MAX)] {
        let request = parse(&format!("EPS.BIG u={u} i={i}")).unwrap();
        let packet = wire::encode_command(&request, 1).unwrap();
        let expected = [u.to_be_bytes(), i.to_be_bytes()].concat();
        assert_eq!(packet[packet.len() - 18..packet.len() - 2], expected, "{u} {i}");
        assert_eq!(wire::decode_command(&packet).unwrap().args, [u.to_string(), i.to_string()]);
    }
    assert!(parse("EPS.BIG u=18446744073709551616 i=0").is_err());
}

#[test]
fn numbers_that_do_not_fit_and_endless_nesting_are_refused() {
    // With one byte for its number, function 257 would be sent as function 1.
    let found = changed("command \"DUMP\"", "command \"BIG\" function=257; command \"DUMP\"");
    assert!(found.iter().any(|problem| problem.contains("function-id-bytes")), "{found:?}");
    let found = changed("event 3 \"Undervoltage\"", "event 3 \"Other\"; event 3 \"Undervoltage\"");
    assert!(found.iter().any(|problem| problem.contains("number 3 too")), "{found:?}");
    assert!(!problems(&"/*".repeat(50_000)).is_empty());
    assert!(!problems(&("/*/".repeat(50_000))).is_empty());
}

#[test]
fn values_are_read_as_the_file_says() {
    install(load(SMALL).unwrap());
    assert_eq!(mission().about, "A bench with one box");
    assert_eq!((mission().name, mission().link.as_ref().unwrap().tm_port), ("Bench", 1235));
    let report = Report::all().next().unwrap();
    // 28.1 V, switches 9 and errors 3 in one byte, a byte skipped, -2 °C.
    let data = [0x6D, 0xC4, 0x93, 0x00, 0xFE, 0xFF];
    assert_eq!(report.value_bytes(), data.len());
    let packet = TelemetryPacket { key: report_key(report), count: 0, time: 1_800_000_000.0, data: &data };
    let bytes = packets().encode_telemetry(&packet).unwrap();
    let reading = packets().read(&bytes).unwrap();
    assert_eq!(reading.time, Some(1_800_000_000.0));
    let values = wire::report_values(&bytes, &reading);
    let shown: Vec<String> = values.iter().map(|v| v.param.text(v.value)).collect();
    assert_eq!(shown, ["28.10 V", "ON", "3", "−2"]);
    // A header of 17 bytes, one byte of SID, then the values.
    assert_eq!(values.iter().map(|v| (v.at - 18, v.len)).collect::<Vec<_>>(), [(0, 2), (2, 1), (2, 1), (4, 2)]);
    let value = |param: Param| values.iter().find(|v| v.param == param).unwrap().value;
    let firstbeep_core::mission::Contents::Values { slots, .. } = report.contents else { panic!("it has values") };
    assert_eq!(wire::encode_values(slots, value), data);
}

#[test]
fn an_unknown_state_is_not_shown_as_a_known_one() {
    install(load(SMALL).unwrap());
    let switches = Param::by_path("EPS.SWITCHES").unwrap();
    assert_eq!([0.0, 9.0, 1.0].map(|n| switches.text(switches.from_packet(n))), ["OFF", "ON", "? (1)"]);
}

#[test]
fn commands_are_packed_as_the_file_says() {
    install(load(SMALL).unwrap());
    let request = parse("EPS.SET_HEATER state=ON limit=-2.5 name=abc").unwrap();
    let packet = wire::encode_command(&request, 7).unwrap();
    // After 11 bytes of headers: function, state 5, -25 tenths, the text.
    assert_eq!(packet[11..packet.len() - 2], [1, 5, 0xFF, 0xE7, b'a', b'b', b'c', 0]);
    assert_eq!(wire::decode_command(&packet), Some(request));
    assert!(parse("EPS.SET_HEATER name=abcd").unwrap_err().contains("3 characters"));
    assert!(parse("EPS.SET_HEATER limit=11").is_err());
    let dump = Command::by_path("EPS.DUMP").unwrap();
    let packet = CommandPacket { key: command_key(dump), count: 0, ack: firstbeep_core::proto::Ack::ALL, data: &[] };
    assert_eq!(packets().encode_command(&packet).unwrap()[7..9], [6, 5]);
    // Nothing here can hold time-tagged commands.
    assert!(!capabilities().schedule && parse("EPS.DUMP at=+10m").is_err());
}

#[test]
fn numbers_of_cfs_and_fprime_are_taken_from_the_file() {
    let cfs = r#"mission "C" standard="cfs" byte-order="little"
        subsystem "APP" { app "SAMPLE" mid=0x1882 event-name="SAMPLE_APP" {
            param "COUNT" type="u32"
            report mid=0x0883 { values "COUNT"; }
            command "NOOP" code=0 does="ping"
            command "PROCESS" code=2
        }; }"#;
    install(load(cfs).unwrap());
    assert_eq!(packets().label(&report_key(Report::all().next().unwrap())), "MID 0x0883");
    let labels: Vec<_> = Command::all().map(|c| packets().label(&command_key(c))).collect();
    assert_eq!(labels, ["MID 0x1882 FC 0", "MID 0x1882 FC 2"]);

    let fprime = r#"mission "F" standard="fprime" { fprime dispatcher=0x10001000; }
        subsystem "REF" { app "SIGNAL" base=0x10005000 {
            param "RATE" type="f32"
            report packet=4 { values "RATE"; }
            event 0x10005003 "Overrun" severity="WARNING_HI"
            command "START" opcode=0x10005001
        }; }"#;
    install(load(fprime).unwrap());
    let start = Command::by_path("REF.START").unwrap();
    assert_eq!((mission().standard, command_key(start).code), (Standard::FPrime, 0x1000_5001));
}

#[test]
fn every_mistake_is_reported_with_its_place() {
    let text = SMALL
        .replace("apid=0x101", "apid=0x999")
        .replace("\"u16\" scale", "\"u99\" scale")
        .replace("critical=#true", "critical=yes kritical=1")
        .replace("shows=\"BUS_V\"", "shows=\"BUS_W\"");
    let found = problems(&text);
    assert!(found[0].starts_with("line 7, column 15: A whole number from 0 to 2047"), "{found:#?}");
    assert!(found.iter().any(|p| p.starts_with("line 8") && p.contains("\"u99\" is not a type")), "{found:#?}");
    assert!(found.iter().any(|p| p.contains("There is no parameter \"BUS_W\"")), "{found:#?}");
    assert!(found.iter().any(|p| p.contains("no property \"kritical\"")), "{found:#?}");
    assert!(found.iter().any(|p| p.contains("#true or #false is expected")), "{found:#?}");
}

#[test]
fn mistakes_are_explained() {
    for (from, to, expected) in [
        ("standard=\"pus\"", "standard=\"pvs\"", "no standard \"pvs\""),
        ("standard=\"pus\"", "standard=\"cfs\"", "settings are of another standard"),
        ("192.168.1.10", "192.168.1", "ip is an address"),
        ("18 80 C0 00", "18 8", "Odd number of hex digits"),
        ("2020-01-01", "2020-02-31", "epoch is a date"),
        ("warning 24 32", "warning 34 32", "limits must rise"),
        ("\"SWITCHES\" \"ERRORS\"", "\"SWITCHES\"", "whole byte"),
        ("choice OFF=0 ON=5", "choice OFF=0 ON=300", "holds numbers from 0 to 255"),
        ("{ range -10 10; }", "", "needs its limits"),
        ("range -10 10", "range -10 10000", "between -3276.8 and 3276.7"),
        ("default=\"2.5\"", "default=\"25\"", "default does not fit"),
        ("arg \"name\"", "arg \"at\"", "option of every command"),
        ("service=6 type=5", "", "needs its number"),
        ("service=6 type=5", "function=1", "same number as another command"),
        ("command \"DUMP\"", "command \"set_heater\"", "already has a command"),
        ("param \"ERRORS\"", "param \"BUS_V\"", "already has a parameter"),
        ("param \"ERRORS\"", "param \"ERR ORS\"", "letters, digits and _"),
        ("event 3", "event", "number and the name of the event"),
        ("subsystem \"EPS\"", "subsystems \"EPS\"", "\"subsystems\" is not known here"),
        ("mission \"Bench\"", "mission", "needs a text in quotes"),
    ] {
        let found = changed(from, to);
        assert!(found.iter().any(|p| p.contains(expected)), "{from} → {to}: {found:#?}");
    }
    assert_eq!(problems("").len(), 1);
    assert!(problems("subsystem \"A\" {\n  app \"B\"\n")[0].starts_with("line "));
    assert!(problems(&"a {\n".repeat(5000))[0].contains("nested too deeply"));
}

#[test]
fn mission_files_in_old_recordings_can_still_be_read() {
    let new = format!("{SMALL}procedure \"P\" subsystem=\"EPS\" {{ step \"wait 1s\"; }}\n");
    let old = new.replace("subsystem", "unit");
    assert!(old.contains("unit \"EPS\"") && old.contains("unit=\"EPS\""));
    assert_eq!(problems(&new), Vec::<String>::new());
    assert_eq!(problems(&old), Vec::<String>::new());
}

#[test]
fn values_can_be_worked_out_from_others() {
    let with = |calc: &str| {
        SMALL.replace("param \"ERRORS\"", &format!("param \"HALF\" unit=\"V\" {calc}\n        param \"ERRORS\""))
    };
    install(load(&with("calc=\"BUS_V / 2\" { alarm high=16; }")).unwrap());
    let half = Param::by_path("EPS.HALF").unwrap();
    assert_eq!(half.formula.as_ref().unwrap().result(|_| 28.0), 14.0);
    assert_eq!((half.decimals, half.text(14.0)), (2, "14.00 V".into()));
    for (calc, expected) in [
        ("calc=\"BUS_V +\"", "ends too early"),
        ("calc=\"OLD * 2\"", "no parameter \"OLD\""),
        ("calc=\"HALF * 2\"", "worked out later"),
        ("calc=\"BUS_V\" type=\"u8\"", "has no type"),
    ] {
        let found = problems(&with(calc));
        assert!(found.iter().any(|p| p.contains(expected)), "{calc}: {found:#?}");
    }
    // No packet can carry it, and `*` leaves it out.
    let listed = with("calc=\"BUS_V\"").replace("values \"TEMP\"", "values \"HALF\"");
    assert!(problems(&listed).iter().any(|p| p.contains("cannot be in a report")), "{:#?}", problems(&listed));
    let all = with("calc=\"BUS_V\"")
        .replace("values \"BUS_V\" \"SWITCHES\" \"ERRORS\"; skip 1; values \"TEMP\";", "values \"*\";");
    assert_eq!(problems(&all), Vec::<String>::new());
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(300))]

    #[test]
    fn random_text_never_stops_the_reader(text in "[ -~\n]{0,300}") {
        let _ = load(&text);
    }

    /// The demonstration with some characters removed, doubled or replaced.
    #[test]
    fn a_damaged_file_never_stops_the_reader(
        cuts in prop::collection::vec((any::<prop::sample::Index>(), 0usize..40, "[ -~]{0,3}"), 1..6)
    ) {
        let mut text: Vec<char> = DEMO.chars().take(6000).collect();
        for (at, length, new) in cuts {
            let at = at.index(text.len());
            let end = (at + length).min(text.len());
            text.splice(at..end, new.chars());
        }
        for problem in load(&text.into_iter().collect::<String>()).err().unwrap_or_default() {
            prop_assert!(problem.line > 0 && !problem.text.is_empty());
        }
    }
}

#[test]
fn a_failure_code_means_what_the_file_says_and_nothing_else() {
    let named = SMALL.replace("    link \"udp\"", "    failure 3 \"Limit out of range\"\n    link \"udp\"");
    install(load(&named).unwrap());
    assert_eq!(failure_text(Some(3)), "Limit out of range");
    // The demonstration has a text for 1. This spacecraft does not.
    assert_eq!(failure_text(Some(1)), "Failure code 1");
    assert_eq!(problems(&named.replace("failure 3", "failure")).len(), 1);
}

#[test]
fn events_of_a_little_processor_are_read_its_way() {
    let text = "mission \"PC\" standard=\"cfs\" byte-order=\"little\"\n\
        subsystem \"A\" { app \"B\" mid=0x1882 { param \"X\" type=\"u8\"; report mid=0x0883; }; }";
    install(load(text).unwrap_or_else(|problems| panic!("{problems:?}")));
    // Sent by cFS 7.0.1 on a PC, after a no-op to its sample app.
    let mut packet = vec![0x08, 0x08, 0xC0, 0x03, 0x00, 0xA5, 0x00, 0x0F, 0x46, 0x29, 0x8D, 0x38, 0, 0, 0, 0];
    packet.extend(b"SAMPLE_APP\0\0\0\0\0\0\0\0\0\0");
    packet.extend([3, 0, 2, 0, 0x42, 0, 0, 0, 1, 0, 0, 0]);
    packet.extend(b"SAMPLE: NOOP command v7.0.0+dev0");
    packet.resize(172, 0);
    let event = packets().read_event(&packet, &packets().read(&packet).unwrap()).unwrap();
    assert_eq!(
        (event.id, event.native, event.text.as_str()),
        (3, Some("Information"), "SAMPLE: NOOP command v7.0.0+dev0")
    );
}
