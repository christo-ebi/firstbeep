//! Packets that were not made by FirstBeep. They come from flight software that
//! others wrote: AcubeSAT's ecss-services inside NASA's cFS 7.0.1, recorded on
//! 30 December 2026. If both sides of a test were ours, both could be wrong.
#![allow(clippy::unwrap_used, reason = "a test may stop at the first surprise")]

use firstbeep_core::format::read_hex;
use firstbeep_core::language::parse;
use firstbeep_core::mission::messages::failure_text;
use firstbeep_core::mission::{file, install, packets};
use firstbeep_core::proto::{Integrity, Severity, Stage};
use firstbeep_core::wire;

const MISSION: &str = include_str!("../../../missions/cfs-pus/mission.kdl");

fn bytes(hex: &str) -> Vec<u8> {
    install(file::load(MISSION).unwrap());
    read_hex(hex).unwrap()
}

#[test]
fn values_are_those_the_app_wrote_into_its_log() {
    let packet = bytes("0901c01b001a200319000d0000839f2364016d5707de083f0109c44261837f9dc2");
    let reading = packets().read(&packet).unwrap();
    assert_eq!((reading.integrity, reading.header.count), (Integrity::Correct, 27));
    let values = wire::report_values(&packet, &reading);
    let shown: Vec<_> = values.iter().map(|v| (v.param.path(), v.param.text(v.value))).collect();
    let logged = [
        ("BUS_V", "27.991 V"),
        ("BUS_I", "2.014 A"),
        ("BAT_TEMP", "21.11 °C"),
        ("HEATER", "ON"),
        ("LIMIT", "2.500 A"),
        ("POWER", "56.378 W"),
    ];
    assert_eq!(shown, logged.map(|(key, text)| (format!("EPS.{key}"), text.to_string())));
}

#[test]
fn the_time_is_the_one_on_board() {
    let packet = bytes("0901c01b001a200319000d0000839f2364016d5707de083f0109c44261837f9dc2");
    // 0x839F2364 tenths of a second after 2020 began.
    let expected = 1_577_836_800.0 + f64::from(0x839F_2364_u32) / 10.0;
    assert!((packets().read(&packet).unwrap().time.unwrap() - expected).abs() < 1e-3);
}

#[test]
fn a_damaged_report_is_noticed() {
    let packet = bytes("0901c018001a200319000a0000839f2346016d5c07de07fc0109c44261a5a68851");
    assert_eq!(packets().read(&packet).unwrap().integrity, Integrity::Wrong);
}

#[test]
fn every_stage_of_a_command_is_understood() {
    for (hex, stage, failure) in [
        ("0901c011001020010100020000839f232e1901c0038f8a", Stage::Accepted, None),
        ("0901c012001220010400000000839f232e1901c0030067363b", Stage::Started, Some("It is so already")),
        ("0900c015001120010500000000839f236a1900c0060169f2", Stage::Progress, None),
        ("0900c016001220010800000000839f236a1900c00600689dbc", Stage::Completed, Some("It was tried and failed")),
    ] {
        let packet = bytes(hex);
        let reading = packets().read(&packet).unwrap();
        let report = packets().read_report(&packet, &reading).unwrap();
        assert_eq!((report.stage, report.ok), (stage, failure.is_none()), "{hex}");
        assert_eq!(report.failure.map(|code| failure_text(Some(code))).as_deref(), failure, "{hex}");
    }
}

#[test]
fn an_event_has_its_severity_number_and_text() {
    let head = "0900c00e004e20050400000000839f235100034576656e742061736b656420666f72206279207468652067726f756e64";
    let packet = bytes(&format!("{head}{}b1dc", "00".repeat(35)));
    let reading = packets().read(&packet).unwrap();
    let event = packets().read_event(&packet, &reading).unwrap();
    assert_eq!((event.id, event.severity), (3, Some(Severity::High)));
    assert_eq!((event.text.as_str(), reading.integrity), ("Event asked for by the ground", Integrity::Correct));
}

/// These were accepted and carried out.
#[test]
fn commands_have_the_bytes_that_the_app_understood() {
    for (line, count, hex) in [
        ("EPS.PING", 1, "1901c00100062f1101000199a6"),
        ("EPS.SET_HEATER state=ON", 2, "1901c00200082f08010001010129f7"),
        ("EPS.SET_LIMIT limit=1.5", 4, "1901c00400092f080100010205dcc7f9"),
        ("OBC.SELF_TEST steps=2 result=FAIL", 9, "1900c00900092f0801000102 02012a5d"),
    ] {
        let expected = bytes(hex);
        assert_eq!(wire::encode_command(&parse(line).unwrap(), count).unwrap(), expected, "{line}");
    }
}

const FPRIME: &str = include_str!("../../../missions/fprime/mission.kdl");

/// From F´ 4.4.2, recorded on 31 December 2026. The app wrote into its log:
/// bus=2.0098 heater=0.8 temperature=19.7500 state=1 limit=2.50 seconds=5.
#[test]
fn an_fprime_packet_with_many_channels_is_read_to_its_end() {
    install(file::load(FPRIME).unwrap());
    let channel = |id: u32, value: &[u8]| {
        let time = [0, 2, 0, 0x6B, 0x35, 0x6E, 0x45, 0, 0x06, 0xA2, 0xFF];
        [&id.to_be_bytes(), time.as_slice(), value].concat()
    };
    let text = [&9u64.to_be_bytes(), b"FirstBeep".as_slice()].concat();
    let mut body = vec![0, 1];
    body.extend(channel(0x1000_3000, &[0x40, 0x00, 0xA0, 0xFE, 0x3F, 0x4C, 0xCC, 0xCD]));
    body.extend(channel(0x1000_3001, &19.75f64.to_be_bytes()));
    // A text in between has no fixed length.
    body.extend(channel(0x1000_3006, &text));
    body.extend(channel(0x1000_3002, &[0, 0, 0, 1]));
    body.extend(channel(0x1000_3005, &[0xFF]));
    let mut packet = vec![0x00, 0x01, 0xC0, 0x06];
    packet.extend((body.len() as u16 - 1).to_be_bytes());
    packet.extend(body);
    let reading = packets().read(&packet).unwrap();
    let values = wire::report_values(&packet, &reading);
    let shown: Vec<_> = values.iter().map(|v| (v.param.id, v.param.text(v.value))).collect();
    let expected = [
        ("Amps_bus", "2.010 A"),
        ("Amps_heater", "0.800 A"),
        ("Temperature", "19.750 °C"),
        ("HeaterState", "ON"),
        ("IsWarm", "TRUE"),
    ];
    assert_eq!(shown, expected.map(|(id, text)| (id, text.to_string())));
    assert_eq!(wire::reports_in(&packet, &reading).len(), 5);
    // Cut off anywhere, it neither stops the program nor invents values.
    for end in 0..packet.len() {
        let mut cut = packet.get(..end).unwrap().to_vec();
        if let Some(length) = cut.get_mut(4..6) {
            length.copy_from_slice(&(end.saturating_sub(7) as u16).to_be_bytes());
        }
        let Ok(reading) = packets().read(&cut) else { continue };
        assert!(wire::report_values(&cut, &reading).len() <= values.len());
    }
}

#[test]
fn fprime_events_get_their_text_from_the_dictionary() {
    install(file::load(FPRIME).unwrap());
    for (hex, text, severity) in [
        ("0002c00500180002010000010002006b356e4400082a321000300200000005", None, Severity::Info),
        ("0002c00700140002100030020002006b356e4400082a4341100000", Some("9 A is not from 0.5 to 5 A"), Severity::Low),
        (
            "0002c00800140002100030050002006b356e4400082a50fffefffe",
            Some("Asked for serious event -2 (0xfffe)"),
            Severity::Medium,
        ),
    ] {
        let packet = read_hex(hex).unwrap();
        let reading = packets().read(&packet).unwrap();
        let event = wire::read_event(&packet, &reading);
        assert_eq!(event.as_ref().map(|event| event.text.as_str()), text, "{hex}");
        let Some(event) = event else { continue };
        let source = firstbeep_core::mission::messages::profile().event_source(&event, None);
        assert_eq!((source.severity, source.app.unwrap().key), (severity, "heater"));
    }
}

/// `OpCodeError`, with its opcode and `VALIDATION_ERROR`.
#[test]
fn an_fprime_refusal_names_its_reason() {
    install(file::load(FPRIME).unwrap());
    let packet = read_hex("0002c00b00150002010000030002006b356e4400082a641000300102").unwrap();
    let report = packets().read_report(&packet, &packets().read(&packet).unwrap()).unwrap();
    let refused = Some(firstbeep_core::proto::Failure::Refused("Failed validation".into()));
    assert_eq!((report.ok, packets().failure(&report)), (false, refused));
}

struct Recorded(Vec<Vec<u8>>);

impl firstbeep_core::source::DataSource for Recorded {
    fn send(&mut self, _packet: &[u8], _now: f64) {}

    fn receive(&mut self, now: f64) -> Vec<firstbeep_core::source::Received> {
        let what = firstbeep_core::source::Crossing::Telemetry;
        self.0.drain(..).map(|bytes| firstbeep_core::source::Received { t: now, what, bytes }).collect()
    }
}

/// cFS sends packets of its own on the same link. They have no PUS header, so
/// their checksum never fits, but nothing is wrong with them.
#[test]
fn packets_of_unknown_apps_are_not_called_damaged() {
    let good = bytes("0901c01b001a200319000d0000839f2364016d5707de083f0109c44261837f9dc2");
    let broken = bytes("0901c018001a200319000a0000839f2346016d5c07de07fc0109c44261a5a68851");
    let too_short_for_pus = bytes("0883c001000b000f46299708000000000000");
    let ci_lab = bytes("0884c0010015000f4629970900000000000000010100000000000000");
    let sent = vec![good, broken, too_short_for_pus.clone(), ci_lab.clone()];
    let mut ground = firstbeep_core::ground::Ground::new(Box::new(Recorded(sent)), 1_798_621_200.0);
    ground.poll(1_798_621_201.0);
    let shown: Vec<_> = ground.packets.iter().map(|p| (p.is_damaged(), p.is_foreign, p.name.as_str())).collect();
    let expected = [
        (false, false, "Housekeeping"),
        (true, false, "Housekeeping"),
        (false, true, "Packet of APID 0x083"),
        (false, true, "Packet of APID 0x084"),
    ];
    assert_eq!(shown, expected);
    // Counted in the same way on the Traffic page: by APID, and not as damaged.
    let counted: Vec<_> = ground.traffic.messages().map(|m| (m.stream.label(), m.name.clone(), m.bytes)).collect();
    let named = |label: &str, name: &str, bytes| (label.to_string(), name.to_string(), bytes);
    for wanted in [
        named("Wrong checksum", "Damaged packets", 33),
        named("Not in mission file", "Packet of APID 0x083", 18),
        named("Not in mission file", "Packet of APID 0x084", 28),
    ] {
        assert!(counted.contains(&wanted), "{wanted:?} in {counted:?}");
    }
    assert_eq!(counted.len(), 4);
    // Only the header is explained. The rest would be guesswork.
    for packet in [too_short_for_pus, ci_lab] {
        let groups: Vec<_> = wire::fields(&packet).iter().map(|field| field.group).collect();
        assert!(!groups.is_empty() && groups.iter().all(|group| *group == "Space packet header"), "{groups:?}");
    }
}
