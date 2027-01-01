//! `firstbeep import-fprime`: makes a mission file from the dictionary that the
//! build of an F´ deployment writes.
//!
//! - `types`: what the types of the dictionary look like in a packet
//! - `write`: lines of a mission file
//!
//! The result is meant to be worked on: limits, units of measurement and names
//! for people are not in a dictionary.

mod types;
mod write;

use std::collections::{BTreeMap, HashSet};
use std::path::Path;

use serde_json::Value;

use crate::check;
use types::{Field, Shape, Types};
use write::{Kdl, quoted};

pub fn run(dictionary: &Path, mission: &Path) -> Result<(), String> {
    if mission.exists() {
        return Err(format!("{} is there already. Your changes in it would be lost", mission.display()));
    }
    let text = std::fs::read_to_string(dictionary).map_err(|e| format!("{}: {e}", dictionary.display()))?;
    let json: Value = serde_json::from_str(&text).map_err(|e| format!("{}: {e}", dictionary.display()))?;
    let (made, left_out) = convert(&json)?;
    // Checked before it is written, so that a mistake is found here.
    check::read(&made, "the mission file made from this dictionary")?;
    std::fs::write(mission, made).map_err(|e| format!("{}: {e}", mission.display()))?;
    println!("Wrote {}", mission.display());
    if !left_out.is_empty() {
        println!("Left out, because FirstBeep cannot show it:\n  {}", left_out.join("\n  "));
    }
    println!("Next: set the link, then add units of measurement, limits, and period=1 for a channel that always comes");
    Ok(())
}

/// Everything of one component instance.
#[derive(Default)]
struct Instance<'a> {
    commands: Vec<&'a Value>,
    events: Vec<&'a Value>,
    channels: Vec<&'a Value>,
}

/// The instances of each module, by name.
type Modules<'a> = BTreeMap<String, BTreeMap<String, Instance<'a>>>;

fn list<'a>(json: &'a Value, name: &str) -> impl Iterator<Item = &'a Value> + use<'a> {
    json.get(name).and_then(Value::as_array).into_iter().flatten()
}

fn text<'a>(json: &'a Value, name: &str) -> &'a str {
    json.get(name).and_then(Value::as_str).unwrap_or_default()
}

/// `Ref.heater.SET_LIMIT` is of the module `Ref`, the instance `heater`.
fn parts(name: &str) -> (String, String, String) {
    let mut words: Vec<&str> = name.split('.').collect();
    let item = words.pop().unwrap_or_default();
    let instance = words.pop().unwrap_or("app");
    let module = if words.is_empty() { "FSW".to_string() } else { words.join("_") };
    (key(&module), key(instance), key(item))
}

fn plain(name: &str) -> String {
    name.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect()
}

/// A name as FirstBeep allows it: letters, digits and `_`, and a letter first.
fn key(name: &str) -> String {
    let plain = plain(name);
    if plain.starts_with(|c: char| c.is_ascii_alphabetic()) { plain } else { format!("X{plain}") }
}

fn number(json: &Value, name: &str) -> Option<u32> {
    json.get(name).and_then(Value::as_u64).and_then(|n| u32::try_from(n).ok())
}

fn sort(json: &Value) -> Modules<'_> {
    let mut modules = Modules::new();
    for item in list(json, "commands") {
        instance_of(&mut modules, item).commands.push(item);
    }
    for item in list(json, "events") {
        instance_of(&mut modules, item).events.push(item);
    }
    for item in list(json, "telemetryChannels") {
        instance_of(&mut modules, item).channels.push(item);
    }
    modules
}

fn instance_of<'a, 'm>(modules: &'m mut Modules<'a>, item: &Value) -> &'m mut Instance<'a> {
    let (module, instance, _) = parts(text(item, "name"));
    modules.entry(module).or_default().entry(instance).or_default()
}

/// The mission file, and what could not be brought into it.
fn convert(json: &Value) -> Result<(String, Vec<String>), String> {
    let types = Types::read(json);
    let dispatched = list(json, "events").find(|event| text(event, "name").ends_with(".OpCodeDispatched"));
    let dispatcher = dispatched.and_then(|event| number(event, "id")?.checked_sub(1));
    let dispatcher =
        dispatcher.ok_or("The dictionary has no command dispatcher, so results of commands are unknown")?;
    let metadata = json.get("metadata").unwrap_or(&Value::Null);
    let name = text(metadata, "deploymentName").rsplit('.').next().filter(|name| !name.is_empty()).unwrap_or("F´");

    let mut out = Writer { kdl: Kdl::default(), types: &types, left_out: vec![], channels: BTreeMap::new() };
    out.kdl.line("// Made by `firstbeep import-fprime`. docs/MISSION-FILE.md explains what can be added.");
    out.kdl.open(&format!("mission {} standard=\"fprime\"", quoted(name)));
    out.kdl.line("// about \"What this spacecraft is\"");
    out.kdl.line(&format!("fprime dispatcher=0x{dispatcher:08X} text-length-bytes={}", types.text_length()));
    out.kdl.line("// The address of the spacecraft, and the UDP ports of its driver.");
    out.kdl.line("link \"udp\" ip=\"127.0.0.1\" tm-port=50000 tc-port=50001");
    out.kdl.close();

    let packets: Vec<&Value> = list(json, "telemetryPacketSets").flat_map(|set| list(set, "members")).collect();
    let mut modules = sort(json);
    merge_silent(&mut modules);
    for (module, instances) in &modules {
        out.subsystem(module, instances, text(metadata, "frameworkVersion"), &packets);
    }
    Ok((out.kdl.text, out.left_out))
}

/// FirstBeep shows a subsystem by one of its values, so a module without any goes to the
/// one with the most.
fn merge_silent(modules: &mut Modules) {
    let count = |instances: &BTreeMap<String, Instance>| instances.values().map(|i| i.channels.len()).sum::<usize>();
    let Some(most) = modules.iter().max_by_key(|(_, instances)| count(instances)).map(|(name, _)| name.clone()) else {
        return;
    };
    let silent: Vec<String> =
        modules.iter().filter(|(_, instances)| count(instances) == 0).map(|(name, _)| name.clone()).collect();
    for name in silent.into_iter().filter(|name| *name != most) {
        let moved = modules.remove(&name).unwrap_or_default();
        if let Some(home) = modules.get_mut(&most) {
            home.extend(moved.into_iter().map(|(instance, items)| (format!("{name}_{instance}"), items)));
        }
    }
}

struct Writer<'a> {
    kdl: Kdl,
    types: &'a Types<'a>,
    left_out: Vec<String>,
    /// The parameters that stand for each channel, by its name in the dictionary.
    channels: BTreeMap<String, Vec<String>>,
}

impl Writer<'_> {
    fn subsystem(&mut self, module: &str, instances: &BTreeMap<String, Instance>, version: &str, packets: &[&Value]) {
        self.kdl.line("");
        self.kdl.open(&format!("subsystem {} name={}", quoted(module), quoted(&module.replace('_', " "))));
        self.kdl.line(&format!("firmware {}", quoted(&format!("F´ {version}"))));
        // Names have to differ within a subsystem. The usual case needs no prefix.
        let mut seen = HashSet::new();
        let items = instances.values().flat_map(|instance| &instance.channels);
        let twice: HashSet<String> = items
            .map(|channel| parts(text(channel, "name")).2.to_lowercase())
            .filter(|item| !seen.insert(item.clone()))
            .collect();
        for (name, instance) in instances {
            self.app(name, instance, &twice);
        }
        self.packets(module, packets);
        self.kdl.close();
    }

    fn app(&mut self, name: &str, instance: &Instance, twice: &HashSet<String>) {
        let id = |item: &&Value| number(item, "id").or(number(item, "opcode"));
        let all = instance.commands.iter().chain(&instance.events).chain(&instance.channels);
        let Some(base) = all.filter_map(id).min() else { return };
        self.kdl.line("");
        self.kdl.open(&format!("app {} base=0x{base:08X}", quoted(name)));
        for channel in &instance.channels {
            self.channel(name, channel, twice);
        }
        for event in &instance.events {
            self.event(event);
        }
        for command in &instance.commands {
            self.command(command);
        }
        self.kdl.close();
    }

    /// A parameter for each number in the channel, and the report that has them.
    fn channel(&mut self, app: &str, channel: &Value, twice: &HashSet<String>) {
        let full = text(channel, "name");
        let Some(id) = number(channel, "id") else { return };
        let item = parts(full).2;
        let item = if twice.contains(&item.to_lowercase()) { format!("{app}_{item}") } else { item };
        let shape = self.types.shape(channel.get("type").unwrap_or(&Value::Null));
        let head = format!("report name={} channel=0x{id:08X}", quoted(&item));
        let fields = match shape {
            Some(Shape::Fields(fields)) if !fields.is_empty() => fields,
            Some(Shape::Text(_)) => return self.kdl.line(&format!("{head} text=#true")),
            _ => {
                self.left_out.push(format!("channel {full}, and channels after it in the same packet"));
                return;
            }
        };
        self.kdl.note(text(channel, "annotation"));
        let mut names = vec![];
        for Field { path, kind } in &fields {
            let name = if path.is_empty() { item.clone() } else { format!("{item}_{}", plain(path)) };
            let states = kind.states.as_ref().map(|states| format!(" {{ states {}; }}", write::choices(states)));
            let decimals = if kind.name.starts_with('f') { " decimals=3" } else { "" };
            self.kdl.line(&format!(
                "param {} type=\"{}\"{decimals}{}",
                quoted(&name),
                kind.name,
                states.unwrap_or_default()
            ));
            names.push(name);
        }
        let values = names.iter().map(|name| quoted(name)).collect::<Vec<_>>().join(" ");
        self.kdl.line(&format!("{head} {{ values {values}; }}"));
        self.channels.insert(full.into(), names);
    }

    /// Packets of `Svc.TlmPacketizer`, for deployments that use it.
    fn packets(&mut self, module: &str, packets: &[&Value]) {
        for packet in packets {
            let members: Vec<&str> = list(packet, "members").filter_map(Value::as_str).collect();
            // A packet is written where its first channel is.
            if members.first().is_none_or(|first| parts(first).0 != module) {
                continue;
            }
            let known: Option<Vec<String>> = members
                .iter()
                .map(|member| {
                    let subsystem = parts(member).0;
                    let names = self.channels.get(*member)?.iter().map(|name| quoted(&format!("{subsystem}.{name}")));
                    Some(names.collect::<Vec<_>>().join(" "))
                })
                .collect();
            let name = text(packet, "name");
            match (known, number(packet, "id")) {
                (Some(values), Some(id)) => {
                    self.kdl.open(&format!("app {} base=0xFFFFF000", quoted(&key(&format!("packet_{name}")))));
                    self.kdl.line(&format!(
                        "report name={} packet={id} {{ values {}; }}",
                        quoted(name),
                        values.join(" ")
                    ));
                    self.kdl.close();
                }
                _ => self.left_out.push(format!("telemetry packet {name}")),
            }
        }
    }

    fn event(&mut self, event: &Value) {
        let full = text(event, "name");
        let Some(id) = number(event, "id") else { return };
        let severity = text(event, "severity");
        // The dispatcher's own events become the results of commands.
        let head = format!("event 0x{id:08X} {} severity={}", quoted(&parts(full).2), quoted(severity));
        match self.arguments(event, false) {
            Some(args) => {
                self.kdl.block(&format!("{head} text={}", quoted(text(event, "format"))), &args);
            }
            None => {
                self.left_out.push(format!("arguments of the event {full}"));
                self.kdl.line(&head);
            }
        }
    }

    fn command(&mut self, command: &Value) {
        let full = text(command, "name");
        let Some(opcode) = number(command, "opcode") else { return };
        let name = parts(full).2;
        let Some(args) = self.arguments(command, true) else {
            self.left_out.push(format!("command {full}"));
            return;
        };
        self.kdl.note(text(command, "annotation"));
        let does = if name == "CMD_NO_OP" { " does=\"ping\"" } else { "" };
        self.kdl.block(&format!("command {} opcode=0x{opcode:08X}{does}", quoted(&name)), &args);
    }

    /// The arguments of a command or an event. None if one is of a type that
    /// FirstBeep cannot send or show.
    fn arguments(&self, item: &Value, is_command: bool) -> Option<Vec<String>> {
        let mut args = vec![];
        for param in list(item, "formalParams") {
            let name = key(text(param, "name"));
            // These are options of every command.
            let name = if ["ack", "at"].contains(&name.to_lowercase().as_str()) { format!("{name}_") } else { name };
            let help = text(param, "annotation");
            let help = if help.is_empty() { String::new() } else { format!(" help={}", quoted(help)) };
            let shape = self.types.shape(param.get("type")?)?;
            let fields = match shape {
                Shape::Text(bytes) => {
                    args.push(format!("arg {} type=\"string\" bytes={bytes}{help}", quoted(&name)));
                    continue;
                }
                Shape::Fields(fields) => fields,
            };
            for Field { path, kind } in fields {
                let name = if path.is_empty() { name.clone() } else { format!("{name}_{}", plain(&path)) };
                let more = match (&kind.states, kind.name.as_str()) {
                    (Some(states), _) => format!(" {{ choice {}; }}", write::choices(states)),
                    (None, "f32") if is_command => " { range -1e30 1e30; }".into(),
                    (None, "f64") if is_command => " { range -1e300 1e300; }".into(),
                    _ => String::new(),
                };
                args.push(format!("arg {} type=\"{}\"{help}{more}", quoted(&name), kind.name));
            }
        }
        Some(args)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Written by the build of F´ 4.4.2 for a small deployment, shortened.
    const DICTIONARY: &str = include_str!("sample.json");

    #[test]
    fn a_real_dictionary_becomes_a_mission_file_without_mistakes() {
        let (text, left_out) = convert(&serde_json::from_str(DICTIONARY).unwrap()).unwrap();
        check::read(&text, "sample").unwrap();
        assert!(left_out.is_empty(), "{left_out:?}");
        for line in [
            "fprime dispatcher=0x01000000 text-length-bytes=8",
            "app \"heater\" base=0x10003000 {",
            "param \"Amps_bus\" type=\"f32\" decimals=3",
            "report name=\"Amps\" channel=0x10003000 { values \"Amps_bus\" \"Amps_heater\"; }",
            "param \"HeaterState\" type=\"i32\" { states OFF=0 ON=1; }",
            "param \"IsWarm\" type=\"u8\" { states FALSE=0 TRUE=255; }",
            "report name=\"LastText\" channel=0x10003006 text=#true",
            "command \"SET_HEATER\" opcode=0x10003000 {",
            "arg \"state\" type=\"i32\" { choice OFF=0 ON=1; }",
            "arg \"text\" type=\"string\" bytes=40",
            "event 0x10003001 \"OverCurrent\" severity=\"WARNING_HI\" text=\"{.3f} A is above the limit of {.3f} A\" {",
        ] {
            assert!(text.contains(line), "{line}\n{text}");
        }
    }

    #[test]
    fn what_cannot_be_shown_is_named() {
        let mut json: Value = serde_json::from_str(DICTIONARY).unwrap();
        json["telemetryChannels"][0]["type"] = serde_json::json!({"name": "Not.Known", "kind": "qualifiedIdentifier"});
        let (_, left_out) = convert(&json).unwrap();
        assert_eq!(left_out.len(), 1);
        assert!(convert(&serde_json::json!({})).unwrap_err().contains("dispatcher"));
    }
}
