//! `firstbeep check-recording`: tells what is missing or damaged in a recording.

use std::path::Path;

use firstbeep_core::format;
use firstbeep_core::proto::packet::split;
use firstbeep_link::record::seconds;
use firstbeep_link::{IncidentKind, Reader, RecordKind};

use crate::packet_counts::PacketCounts;

/// Records that are read at a time.
const PAGE: usize = 10_000;

pub fn run(path: &Path) -> Result<(), String> {
    let explain = |e: firstbeep_link::session::Error| format!("{}: {e}", path.display());
    let reader = Reader::open(path).map_err(explain)?;
    let overview = reader.overview().map_err(explain)?;
    let (first, last) = (seconds(overview.first_t), seconds(overview.last_t));
    println!("{} to {} UTC", format::stamp(first), format::stamp(last));
    println!("{} records, {} of them commands", overview.records, overview.commands);
    let packets = count_packets(&reader).map_err(explain)?;
    println!("{} telemetry packets", packets.telemetry);

    let mut problems = reader.damage().map_err(explain)?;
    for (from, to) in reader.missing_ids().map_err(explain)? {
        problems.push(format!("Records {from} to {to} were not stored"));
    }
    let mut is_open = false;
    for incident in reader.incidents().map_err(explain)? {
        let at = format::stamp(seconds(incident.t));
        if incident.kind == IncidentKind::Started && is_open {
            problems.push(format!("{at}: the recorder had been cut off, and started again"));
        }
        is_open = incident.kind != IncidentKind::Stopped;
        if incident.kind.is_loss() || incident.kind == IncidentKind::NotSent {
            problems.push(format!("{at}: {}", incident.kind.text(incident.count)));
        }
    }
    problems.extend(packets.problems_since(&PacketCounts::default()));
    if problems.is_empty() {
        println!("Nothing is missing");
        return Ok(());
    }
    Err(problems.join("\n"))
}

fn count_packets(reader: &Reader) -> firstbeep_link::session::Result<PacketCounts> {
    let mut packets = PacketCounts::default();
    let mut after = 0;
    loop {
        let page = reader.records(after, PAGE)?;
        let Some(last) = page.last() else { return Ok(packets) };
        after = last.id;
        for record in page.iter().filter(|record| record.kind == RecordKind::Telemetry) {
            split(&record.bytes).for_each(|packet| packets.add(packet));
        }
    }
}
