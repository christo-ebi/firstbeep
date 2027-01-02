//! Reads a mission file: the subsystems, apps, telemetry and commands of a
//! spacecraft, written in KDL. `docs/MISSION-FILE.md` explains it to its authors.
//!
//! - `reader`: nodes of the file, and the collection of mistakes
//! - `header`: name, packet standard and link
//! - `parts`: subsystems, apps and parameters
//! - `messages`: reports, commands and events, which refer to parameters

mod header;
mod messages;
mod parts;
mod reader;

use std::collections::HashSet;

use firstbeep_proto::{Ack, CommandPacket, EncodeError, EventReport, MessageKey, Standard, TelemetryPacket};
use kdl::KdlDocument;

pub use reader::Problem;
use reader::{Node, Reader};

use super::messages::{command_key, command_prefix, report_key};
use super::{App, Command, EventDef, Mission, Procedure, Report, Subsystem, install, packets};
use crate::language::{Entry, read_entry};
use parts::Parts;

/// More than any mission needs. Deeper files could exhaust the reader.
const DEEPEST: usize = 16;
const LONGEST: usize = 16 * 1024 * 1024;

/// Reads a mission file. Returns everything that is wrong with it, not only the
/// first mistake.
///
/// The mission stays in memory until the program ends, because handles and
/// names point into it. A program loads one, at its start.
pub fn load(text: &str) -> Result<&'static Mission, Vec<Problem>> {
    let reader = Reader::new(text);
    if let Err(at) = check_depth(text) {
        reader.complain(at, "This is nested too deeply, or the file is too long");
        return Err(reader.into_problems());
    }
    let document: KdlDocument = match text.parse::<KdlDocument>() {
        Ok(document) => document,
        Err(error) => {
            for wrong in &error.diagnostics {
                let what = wrong.message.as_ref().or(wrong.label.as_ref());
                reader.complain(wrong.span.offset(), what.map_or("This cannot be read", String::as_str));
            }
            return Err(reader.into_problems());
        }
    };
    let mission = read(&reader, &document);
    if let Some(mission) = mission.filter(|_| !reader.has_problems()) {
        let mission: &'static Mission = Box::leak(Box::new(mission));
        check_messages(&reader, mission, &document);
        if !reader.has_problems() {
            return Ok(mission);
        }
    }
    Err(reader.into_problems())
}

/// Finds the place where braces go too deep. Braces in texts count too, which
/// is harmless with a limit this high.
pub(super) fn check_depth(text: &str) -> Result<(), usize> {
    if text.len() > LONGEST {
        return Err(LONGEST);
    }
    let mut depth = 0usize;
    let mut before = 0;
    for (at, byte) in text.bytes().enumerate() {
        match (before, byte) {
            // Comments can stand in comments too. A sign belongs to only one of them.
            (b'/', b'*') => (depth, before) = (depth + 1, 0),
            (b'*', b'/') => (depth, before) = (depth.saturating_sub(1), 0),
            (_, b'{' | b'(') => (depth, before) = (depth + 1, byte),
            (_, b'}' | b')') => (depth, before) = (depth.saturating_sub(1), byte),
            _ => before = byte,
        }
        if depth > DEEPEST {
            return Err(at);
        }
    }
    Ok(())
}

/// Recordings keep the mission file of their time. It said "unit" until 2027.
fn is_subsystem(kind: &str) -> bool {
    ["subsystem", "unit"].contains(&kind)
}

fn read(reader: &Reader, document: &KdlDocument) -> Option<Mission> {
    let nodes: Vec<Node> = document.nodes().iter().map(|node| Node::new(reader, node)).collect();
    for node in &nodes {
        if !is_subsystem(node.kind()) && !["mission", "procedure"].contains(&node.kind()) {
            node.complain(format!("\"{}\" is not known here. Possible: mission, subsystem, procedure", node.kind()));
        }
    }
    let mut heads = nodes.iter().filter(|node| node.kind() == "mission");
    let Some(head) = heads.next() else {
        reader.complain(0, "The file needs a line such as: mission \"FlatSat\" standard=\"pus\"");
        return None;
    };
    heads.for_each(|more| more.complain("There is already a mission in this file"));
    let header = header::read(*head)?;

    let mut parts = Parts::default();
    nodes.iter().filter(|node| is_subsystem(node.kind())).for_each(|node| parts.add_subsystem(*node, &header));
    if parts.subsystems.is_empty() {
        head.complain("The mission has no subsystem");
    }
    parts.read_formulas();
    parts.choose_heroes();
    let messages = messages::read(&parts, &header);
    let procedures = nodes.iter().filter(|node| node.kind() == "procedure");
    let procedures = procedures.filter_map(|node| read_procedure(*node, &parts)).collect::<Vec<_>>();
    Some(Mission {
        name: header.name,
        about: header.about,
        standard: header.standard,
        packets: header.packets,
        subsystems: parts.subsystems,
        scheduler: parts.scheduler,
        apps: parts.apps,
        params: parts.params,
        reports: messages.reports,
        commands: messages.commands,
        events: messages.events,
        events_by_param: header.events_by_param,
        procedures,
        link: header.link,
        failures: header.failures,
        report_index: Default::default(),
    })
}

fn read_procedure(node: Node, parts: &Parts) -> Option<Procedure> {
    node.allow(1, &["name", "requirement", "subsystem", "unit"], &["step"]);
    let word = if node.has("unit") { "unit" } else { "subsystem" };
    node.needs(word);
    let steps: Vec<&str> = node.all("step").filter_map(Node::text).collect();
    if steps.is_empty() {
        node.complain("The procedure has no step");
    }
    let id = node.text()?;
    let key = node.property_text(word)?;
    let Some(subsystem) = parts.subsystems.iter().position(|subsystem| subsystem.key == key) else {
        node.complain(format!("There is no subsystem \"{key}\""));
        return None;
    };
    Some(Procedure {
        id: keep(id),
        name: keep(node.property_text("name").unwrap_or(id)),
        requirement: keep(node.property_text("requirement").unwrap_or_default()),
        subsystem: Subsystem::at(subsystem as u16),
        script: keep(&steps.join("; ")),
    })
}

/// Checks what can only be known once the mission is complete: that each message
/// has a number of its own, and that procedures can be read.
fn check_messages(reader: &Reader, mission: &'static Mission, document: &KdlDocument) {
    let before = super::MISSION.get();
    let standard = super::STANDARD.get();
    install(mission);
    let mut taken: HashSet<MessageKey> = HashSet::new();
    let line = |kind: &str, app: App, name: &str| find(document, kind, app, name);
    for report in Report::all() {
        if !taken.insert(report_key(report)) {
            let at = line("report", report.app, &report.number.to_string());
            reader.complain(at, format!("{} has the same number as another report", report.name));
        }
    }
    for command in Command::offered() {
        if !taken.insert(command_key(command)) {
            let at = line("command", command.app, command.name);
            reader.complain(at, format!("{} has the same number as another command", command.full_path()));
        }
    }
    for event in &mission.events {
        let same = |other: &&EventDef| other.app == event.app && other.id == event.id;
        if mission.events.iter().filter(same).count() > 1 {
            let at = line("event", event.app, event.name);
            reader.complain(at, format!("Another event of this app has the number {} too", event.id));
        }
    }
    if mission.standard == Standard::Pus {
        check_numbers_fit(reader, mission, &line);
    }
    for procedure in &mission.procedures {
        let problem = match read_entry(procedure.script, None) {
            Ok(Entry::Command(_) | Entry::Queue(_)) => continue,
            Ok(_) => "A procedure is a list of steps".into(),
            Err(problem) => problem,
        };
        let node = document.nodes().iter().find(|n| n.get(0).and_then(|v| v.as_string()) == Some(procedure.id));
        reader.complain(node.map_or(0, |n| n.name().span().offset()), problem);
    }
    super::MISSION.set(before);
    super::STANDARD.set(standard);
}

/// PUS numbers reports, events and functions with as many bytes as the mission says. One
/// that needs more would be cut, and stand for another one. So each is written into a
/// packet and read again.
fn check_numbers_fit(reader: &Reader, mission: &Mission, line: &impl Fn(&str, App, &str) -> usize) {
    const HOW: &str = "needs more bytes than it has. See";
    let is_same = |packet: Result<Vec<u8>, EncodeError>, key: MessageKey| {
        packet.ok().and_then(|packet| Some(packets().read(&packet).ok()?.key == key)).unwrap_or(false)
    };
    for report in Report::all() {
        let key = report_key(report);
        if !is_same(packets().encode_telemetry(&TelemetryPacket { key, count: 0, time: 0.0, data: &[] }), key) {
            let at = line("report", report.app, &report.number.to_string());
            reader.complain(at, format!("The number {} {HOW} report-id-bytes", report.number));
        }
    }
    for command in Command::offered() {
        let (key, data) = (command_key(command), command_prefix(command));
        if !is_same(packets().encode_command(&CommandPacket { key, count: 0, ack: Ack::ALL, data }), key) {
            let at = line("command", command.app, command.name);
            reader.complain(at, format!("The number of {} {HOW} function-id-bytes", command.name));
        }
    }
    for event in &mission.events {
        let sent = EventReport { id: event.id, severity: None, app: None, native: None, text: String::new() };
        let read = packets().encode_event(event.app.apid, &sent, 0, 0.0).ok().and_then(|packet| {
            let reading = packets().read(&packet).ok()?;
            packets().read_event(&packet, &reading)
        });
        if read.is_none_or(|read| read.id != event.id) {
            let at = line("event", event.app, event.name);
            reader.complain(at, format!("The number {} {HOW} event-id-bytes", event.id));
        }
    }
}

/// Where a report or command of an app stands in the file.
fn find(document: &KdlDocument, kind: &str, app: App, name: &str) -> usize {
    let is_called = |node: &&kdl::KdlNode, name: &str| {
        node.get(0)
            .is_some_and(|v| v.as_string() == Some(name) || v.as_integer().is_some_and(|n| n.to_string() == name))
    };
    let subsystem = document.nodes().iter().find(|n| is_subsystem(n.name().value()) && is_called(n, app.subsystem.key));
    let app = subsystem.and_then(|u| u.iter_children().find(|n| n.name().value() == "app" && is_called(n, app.key)));
    let node = app.and_then(|a| a.iter_children().filter(|n| n.name().value() == kind && is_called(n, name)).last());
    node.map_or(0, |n| n.name().span().offset())
}

/// Keeps a text for as long as the program runs.
fn keep(text: &str) -> &'static str {
    Box::leak(text.into())
}

fn keep_all<T>(list: Vec<T>) -> &'static [T] {
    Box::leak(list.into_boxed_slice())
}
