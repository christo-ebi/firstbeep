//! The `mission` line: name, packet standard, and how the spacecraft is reached.

use firstbeep_proto::{
    Cfs, CfsFormat, FPrime, FPrimeFormat, PacketStandard, Pus, PusFormat, Standard, TimeFormat, time,
};

use super::keep;
use super::reader::Node;
use crate::format::{read_date, read_hex};
use crate::mission::LinkDef;

pub(super) struct Header {
    pub name: &'static str,
    pub about: &'static str,
    pub standard: Standard,
    pub packets: &'static dyn PacketStandard,
    /// Values stand lowest byte first, unless they say otherwise.
    pub is_little: bool,
    pub events_by_param: bool,
    pub link: Option<LinkDef>,
    pub failures: Vec<(u16, &'static str)>,
}

pub(super) fn read(node: Node) -> Option<Header> {
    let settings = ["pus", "cfs", "fprime"];
    node.allow(1, &["standard", "byte-order"], &["about", "events", "failure", "link", "pus", "cfs", "fprime"]);
    node.needs("standard");
    let key = node.property_text("standard")?;
    let Some(standard) = Standard::from_key(key) else {
        node.complain(format!("There is no standard \"{key}\". Possible: {}", settings.join(", ")));
        return None;
    };
    for other in settings.into_iter().filter(|name| *name != key).filter_map(|name| node.child(name)) {
        other.complain(format!("These settings are of another standard. This mission uses \"{key}\""));
    }
    let own = node.child(key);
    let is_little = is_little(node).unwrap_or(false);
    let packets: &'static dyn PacketStandard = match standard {
        Standard::Pus => Box::leak(Box::new(Pus { format: own.map_or(PusFormat::DEFAULT, read_pus) })),
        Standard::Cfs => {
            Box::leak(Box::new(Cfs { format: CfsFormat { is_little, ..own.map_or(CfsFormat::DEFAULT, read_cfs) } }))
        }
        Standard::FPrime => Box::leak(Box::new(FPrime { format: own.map_or(FPrimeFormat::DEFAULT, read_fprime) })),
    };
    let events = node.child("events");
    events.iter().for_each(|events| events.allow(0, &["numbered-by"], &[]));
    Some(Header {
        name: keep(node.text()?),
        about: node.child("about").and_then(Node::text).map_or("", keep),
        standard,
        packets,
        is_little,
        events_by_param: events.and_then(|e| e.property_text("numbered-by")) == Some("parameter"),
        link: node.child("link").and_then(read_link),
        failures: node.all("failure").filter_map(read_failure).collect(),
    })
}

/// The `byte-order` property, if there is one.
pub(super) fn is_little(node: Node) -> Option<bool> {
    match node.property_text("byte-order")? {
        "little" => Some(true),
        "big" => Some(false),
        _ => {
            node.complain("byte-order is \"big\" or \"little\"");
            None
        }
    }
}

fn read_pus(node: Node) -> PusFormat {
    node.allow(0, &["report-id-bytes", "event-id-bytes", "function-id-bytes", "step-id-bytes", "source-id"], &["time"]);
    let usual = PusFormat::DEFAULT;
    let bytes = |name, usual: u8| node.property_whole(name, 1..=4).map_or(usual, |n| n as u8);
    PusFormat {
        time: node.child("time").and_then(read_time).unwrap_or(usual.time),
        report_id: bytes("report-id-bytes", usual.report_id),
        event_id: bytes("event-id-bytes", usual.event_id),
        function_id: bytes("function-id-bytes", usual.function_id),
        step_id: node.property_whole("step-id-bytes", 0..=4).map_or(usual.step_id, |n| n as u8),
        source_id: node.property_whole("source-id", 0..=0xFFFF).map_or(usual.source_id, |n| n as u16),
    }
}

fn read_time(node: Node) -> Option<TimeFormat> {
    match node.text()? {
        "cds" => {
            node.allow(1, &["epoch", "preamble"], &[]);
            let preamble = !node.has("preamble") || node.is_set("preamble");
            Some(TimeFormat::Cds { epoch: epoch(node, time::EPOCH_1958), preamble })
        }
        "cuc" => {
            node.allow(1, &["epoch", "coarse", "fine"], &[]);
            let coarse = node.property_whole("coarse", 1..=4).unwrap_or(4) as u8;
            let fine = node.property_whole("fine", 0..=3).unwrap_or(0) as u8;
            Some(TimeFormat::cuc(coarse, fine, epoch(node, time::EPOCH_1958)))
        }
        "count" => {
            node.allow(1, &["epoch", "bytes", "tick"], &[]);
            let len = node.property_whole("bytes", 1..=8).unwrap_or(4) as u8;
            let tick = node.property_number("tick").unwrap_or(1.0);
            if tick <= 0.0 {
                node.complain("tick is the length of one count in seconds, so it is above 0");
                return None;
            }
            Some(TimeFormat::Count { epoch: epoch(node, 0.0), len, tick })
        }
        _ => {
            node.complain("The time format is \"cds\", \"cuc\" or \"count\"");
            None
        }
    }
}

fn epoch(node: Node, usual: f64) -> f64 {
    let Some(text) = node.property_text("epoch") else { return usual };
    read_date(text).unwrap_or_else(|| {
        node.complain("epoch is a date such as \"2020-01-01\"");
        usual
    })
}

fn read_cfs(node: Node) -> CfsFormat {
    node.allow(0, &["epoch"], &[]);
    CfsFormat { epoch: epoch(node, CfsFormat::DEFAULT.epoch), ..CfsFormat::DEFAULT }
}

fn read_fprime(node: Node) -> FPrimeFormat {
    node.allow(0, &["dispatcher", "text-length-bytes"], &[]);
    let dispatcher = node.property_whole("dispatcher", 0..=0xFFFF_FFFF);
    let usual = FPrimeFormat::DEFAULT;
    FPrimeFormat {
        dispatcher: dispatcher.map_or(usual.dispatcher, |n| n as u32),
        text_length: node.property_whole("text-length-bytes", 1..=8).map_or(usual.text_length, |n| n as u8),
    }
}

/// What a failure code of this mission means.
fn read_failure(node: Node) -> Option<(u16, &'static str)> {
    node.allow(2, &[], &[]);
    let mut words = node.words();
    let (Some(number), Some(text)) = (words.next(), words.next()) else {
        node.complain("\"failure\" needs a number and a text, such as: failure 3 \"Limit out of range\"");
        return None;
    };
    Some((node.as_whole(number, 0..=0xFFFF)? as u16, keep(node.as_text(text)?)))
}

fn read_link(node: Node) -> Option<LinkDef> {
    node.allow(1, &["ip", "tm-port", "tc-port", "start-again"], &["on-start"]);
    if node.text()? != "udp" {
        node.complain("The link is \"udp\"");
    }
    ["ip", "tm-port", "tc-port"].into_iter().for_each(|name| node.needs(name));
    let ip = node.property_text("ip")?.parse();
    if ip.is_err() {
        node.complain("ip is an address such as \"192.168.1.10\"");
    }
    let port = |name| node.property_whole(name, 1..=65_535).map(|n| n as u16);
    let on_start = node.all("on-start").filter_map(|start| {
        start.allow(0, &["raw"], &[]);
        start.needs("raw");
        read_hex(start.property_text("raw")?).map_err(|problem| start.complain(problem)).ok()
    });
    let is_left_out = node.properties().all(|(name, _)| name != "start-again");
    let starts_again = is_left_out || node.is_set("start-again");
    Some(LinkDef {
        on_start: on_start.collect(),
        starts_again,
        ip: ip.ok()?,
        tm_port: port("tm-port")?,
        tc_port: port("tc-port")?,
    })
}
