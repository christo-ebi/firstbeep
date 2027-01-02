//! Reports, commands and events of each app.

use super::header::Header;
use super::parts::{Parts, read_choices, read_encoding, read_key};
use super::reader::Node;
use super::{keep, keep_all};
use crate::mission::standards::profile_of;
use crate::mission::{
    App, ArgDef, ArgKind, CommandDef, Contents, Encoding, EventDef, NumberKind, Operation, Param, ReportDef,
    ScheduleOperation, Slot,
};

/// What a command can do apart from calling a function.
const DOES: [(&str, Operation); 7] = [
    ("ping", Operation::ConnectionTest),
    ("set-report-period", Operation::ReportPeriod),
    ("enable-schedule", Operation::Schedule(ScheduleOperation::Enable)),
    ("disable-schedule", Operation::Schedule(ScheduleOperation::Disable)),
    ("reset-schedule", Operation::Schedule(ScheduleOperation::Reset)),
    ("delete-scheduled", Operation::Schedule(ScheduleOperation::Delete)),
    ("report-schedule", Operation::Schedule(ScheduleOperation::Report)),
];
/// Most bytes of values in one packet.
const LARGEST: usize = 65_000;

#[derive(Default)]
pub(super) struct Messages {
    pub reports: Vec<ReportDef>,
    pub commands: Vec<CommandDef>,
    pub events: Vec<EventDef>,
}

/// Where a message is read: its app, and the file around it.
struct Place<'a, 'b> {
    parts: &'b Parts<'a>,
    header: &'b Header,
    app: usize,
    subsystem: usize,
}

pub(super) fn read(parts: &Parts, header: &Header) -> Messages {
    let mut messages = Messages::default();
    for (app, (subsystem, node)) in parts.app_nodes.iter().enumerate() {
        let place = Place { parts, header, app, subsystem: *subsystem };
        for (i, report) in node.all("report").enumerate() {
            messages.reports.extend(place.report(report, i + 1));
        }
        for command in node.all("command") {
            let read = place.command(command);
            let is_double = |c: &CommandDef| {
                messages.commands.iter().any(|m| m.app == c.app && m.name.eq_ignore_ascii_case(c.name))
            };
            if let Some(double) = read.as_ref().filter(|c| is_double(c)) {
                command.complain(format!("This app already has a command \"{}\"", double.name));
            }
            messages.commands.extend(read);
        }
        messages.events.extend(node.all("event").filter_map(|event| place.event(event)));
    }
    if messages.reports.len().max(messages.commands.len()) > usize::from(u16::MAX) {
        parts.app_nodes.iter().take(1).for_each(|(_, node)| node.complain("The mission has too many messages"));
    }
    messages
}

impl Place<'_, '_> {
    fn app(&self) -> App {
        App::at(self.app as u16)
    }

    fn report(&self, node: Node, position: usize) -> Option<ReportDef> {
        let known = ["name", "period", "mid", "packet", "channel", "block", "changes", "text"];
        node.allow(1, &known, &["values", "skip"]);
        let given = node.words().next();
        let number = match given {
            Some(entry) => node.as_whole(entry, 0..=0xFFFF)? as u16,
            None => position as u16,
        };
        let block = node.property_whole("block", 1..=LARGEST as i64);
        let contents = match block {
            Some(bytes) => Contents::Block { bytes: bytes as u16, changes: node.is_set("changes") },
            None if node.is_set("text") => Contents::Text,
            None => self.values(node)?,
        };
        let is_channel = node.has("channel");
        let code = |name, highest| node.property_whole(name, 0..=highest).map(|n| n as u32);
        Some(ReportDef {
            app: self.app(),
            number,
            code: code("mid", 0xFFFF).or(code("packet", 0xFFFF_FFFF)).or(code("channel", 0xFFFF_FFFF)),
            is_channel,
            name: node.property_text("name").map_or_else(|| keep(&format!("Report {number}")), keep),
            period: node.property_whole("period", 0..=86_400).unwrap_or(if is_channel { 0 } else { 1 }) as u32,
            contents,
        })
    }

    /// Places the values one after the other.
    fn values(&self, node: Node) -> Option<Contents> {
        let mut slots = vec![];
        let mut bit = 0usize;
        for part in node.children() {
            if part.kind() == "skip" {
                part.allow(1, &["bits"], &[]);
                let bytes = part.words().next().and_then(|entry| part.as_whole(entry, 1..=LARGEST as i64));
                let bits = part.property_whole("bits", 1..=LARGEST as i64);
                bit += bytes.unwrap_or(0) as usize * 8 + bits.unwrap_or(0) as usize;
                continue;
            }
            part.allow(usize::MAX, &[], &[]);
            let named: Vec<Param> = match part.texts()[..] {
                ["*"] => self.parts.params_of(self.app).collect(),
                ref names => names.iter().filter_map(|name| self.parts.param(part, self.subsystem, name)).collect(),
            };
            for param in named {
                self.parts.check_is_sent(part, param);
                let encoding = self.parts.encoding_of(param)?;
                if encoding.little && !bit.is_multiple_of(8) {
                    part.complain("A little endian value has to start at a whole byte. Use skip bits=…");
                }
                slots.push(Slot { param, bit: bit as u32 });
                bit += usize::from(encoding.bits);
            }
            if bit > LARGEST * 8 {
                part.complain("The report is longer than a packet can be");
                return None;
            }
        }
        if bit > LARGEST * 8 {
            node.complain("The report is longer than a packet can be");
        }
        // In cFS, the counters of commands can be all there is.
        let has_counters = !profile_of(self.header.standard).report_prefix(0, 0).is_empty();
        if slots.is_empty() && !has_counters {
            node.complain("The report has no values. Write values \"*\", values \"A\" \"B\" or block=64");
        }
        if !bit.is_multiple_of(8) {
            node.complain(format!(
                "The values take {bit} bits, which are not whole bytes. Use skip bits={}",
                8 - bit % 8
            ));
        }
        Some(Contents::Values { slots: keep_all(slots), bytes: bit.div_ceil(8) as u16 })
    }

    fn command(&self, node: Node) -> Option<CommandDef> {
        const NUMBERS: [&str; 6] = ["function", "service", "type", "code", "opcode", "does"];
        node.allow(
            1,
            &["title", "shows", "critical", "function", "service", "type", "code", "opcode", "does"],
            &["help", "arg"],
        );
        let name = read_key(node)?;
        if !NUMBERS.iter().any(|name| node.has(name)) {
            node.complain("The command needs its number: function=…, service=… type=…, code=…, opcode=… or does=…");
        }
        let code = |name, highest| node.property_whole(name, 0..=highest).map(|n| n as u32);
        // cFS function codes have seven bits.
        let code = code("code", 0x7F).or(code("opcode", 0xFFFF_FFFF));
        let shows = node.property_text("shows").and_then(|name| self.parts.param(node, self.subsystem, name));
        let args: Vec<ArgDef> = node.all("arg").filter_map(|arg| self.arg(arg, true)).collect();
        for (i, arg) in args.iter().enumerate() {
            if args.iter().take(i).any(|other| other.name.eq_ignore_ascii_case(arg.name)) {
                node.complain(format!("The argument \"{}\" is there twice", arg.name));
            }
        }
        Some(CommandDef {
            app: self.app(),
            name,
            title: node.property_text("title").map_or(name, keep),
            help: node.child("help").and_then(Node::text).map_or("", keep),
            operation: self.operation(node, code)?,
            code,
            args: keep_all(args),
            critical: node.is_set("critical"),
            shows: shows.unwrap_or_else(|| self.parts.main_param(self.app, self.subsystem)),
        })
    }

    fn operation(&self, node: Node, code: Option<u32>) -> Option<Operation> {
        if let Some(what) = node.property_text("does") {
            let found = DOES.iter().find(|(name, _)| *name == what);
            if found.is_none() {
                node.complain(format!("does is one of {}", DOES.map(|(name, _)| name).join(", ")));
            }
            return found.map(|(_, operation)| *operation);
        }
        if node.has("service") || node.has("type") {
            node.needs("service");
            node.needs("type");
            let number = |name| node.property_whole(name, 0..=255).map(|n| n as u8);
            return Some(Operation::Request { service: number("service")?, subtype: number("type")? });
        }
        let function = node.property_whole("function", 0..=0xFFFF_FFFF).map(|n| n as u32);
        Some(Operation::Function(function.or(code)?))
    }

    /// An argument of a command, or of an event, which nobody types.
    fn arg(&self, node: Node, is_typed: bool) -> Option<ArgDef> {
        node.allow(
            1,
            &["type", "default", "help", "unit", "scale", "offset", "byte-order", "bytes"],
            &["choice", "range"],
        );
        let name = read_key(node)?;
        if is_typed && ["ack", "at"].contains(&name.to_lowercase().as_str()) {
            node.complain(format!("\"{name}\" is an option of every command, so an argument needs another name"));
        }
        let text = node.property_text("type").filter(|name| ["text", "string"].contains(name));
        let (kind, encoding) = if let Some(text) = text {
            if text == "string" && self.header.standard != firstbeep_proto::Standard::FPrime {
                node.complain("type=\"string\" is for F´. Here a text has a fixed length: type=\"text\"");
            }
            node.needs("bytes");
            let bytes = node.property_whole("bytes", 2..=1024)? as u16;
            // Not used for text.
            let plain = Encoding { kind: NumberKind::Unsigned, bits: 8, little: false, scale: 1.0, offset: 0.0 };
            (ArgKind::Text { bytes, is_sized: text == "string" }, plain)
        } else {
            let encoding = read_encoding(node, self.header)?;
            if !encoding.is_whole_bytes() {
                node.complain("An argument takes whole bytes: u8, i16, u32, f32 …");
            }
            (read_kind(node, encoding, is_typed)?, encoding)
        };
        let first = match kind {
            ArgKind::Choice { options, .. } => options.first().copied().unwrap_or("").to_string(),
            ArgKind::Number { low, .. } => low.to_string(),
            ArgKind::Whole { low, .. } => low.to_string(),
            ArgKind::Text { .. } => String::new(),
        };
        let default = node.property_text("default").map_or_else(|| keep(&first), keep);
        let help = node.property_text("help").map_or("", keep);
        let arg = ArgDef { name, kind, encoding, default, help };
        if let Err(problem) = arg.check(default) {
            node.complain(format!("The default does not fit: {problem}"));
        }
        Some(arg)
    }

    fn event(&self, node: Node) -> Option<EventDef> {
        node.allow(2, &["severity", "shows", "text"], &["arg"]);
        let mut words = node.words();
        let (Some(id), Some(name)) = (words.next(), words.next().and_then(|name| name.value().as_string())) else {
            node.complain("Write the number and the name of the event: event 3 \"Undervoltage\"");
            return None;
        };
        let severity = node.property_text("severity").and_then(|name| {
            let found = profile_of(self.header.standard).severity_named(name);
            if found.is_none() {
                node.complain(format!("\"{name}\" is not a severity that this standard defines for a dictionary"));
            }
            found
        });
        let shows = node.property_text("shows").and_then(|name| self.parts.param(node, self.subsystem, name));
        let id = node.as_whole(id, 0..=0xFFFF_FFFF)? as u32;
        let args = keep_all(node.all("arg").filter_map(|arg| self.arg(arg, false)).collect());
        let text = node.property_text("text").map(|text| (keep(text), &*args));
        Some(EventDef { app: self.app(), id, name: keep(name), severity, shows, text })
    }
}

/// The values an argument can take.
fn read_kind(node: Node, encoding: Encoding, is_typed: bool) -> Option<ArgKind> {
    if let Some(choice) = node.child("choice") {
        let (options, numbers) = read_choices(choice, encoding);
        return Some(ArgKind::Choice { options, numbers });
    }
    let (lowest, highest) = encoding.range();
    let Some(range) = node.child("range") else {
        if encoding.is_whole_number() {
            let (low, high) = encoding.whole_range();
            return Some(ArgKind::Whole { low, high });
        }
        if !is_typed {
            return Some(ArgKind::Number { low: lowest, high: highest, eng: "" });
        }
        node.complain("The argument needs its limits: { range 0 100; }");
        return None;
    };
    range.allow(2, &[], &[]);
    let numbers: Vec<f64> = range.words().filter_map(|entry| range.as_number(entry)).collect();
    let [low, high] = numbers[..] else {
        range.complain("Write the lowest and the highest value: range 0 100");
        return None;
    };
    if low > high || low < lowest || high > highest {
        range.complain(format!("The range must rise and lie between {lowest} and {highest}"));
    }
    if encoding.is_whole_number() {
        // Exactly as written. As fractions, the largest would be rounded.
        let whole: Vec<i128> = range.words().filter_map(|entry| entry.value().as_integer()).collect();
        let (low, high) = if let [low, high] = whole[..] { (low, high) } else { (low as i128, high as i128) };
        return Some(ArgKind::Whole { low, high });
    }
    Some(ArgKind::Number { low, high, eng: node.property_text("unit").map_or("", keep) })
}
