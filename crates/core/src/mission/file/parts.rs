//! Subsystems, their apps, and the parameters of each app.

use super::header::{Header, is_little};
use super::reader::Node;
use super::{keep, keep_all};
use crate::mission::{App, AppDef, Encoding, Formula, NOT_SET, Origin, Param, ParamDef, Subsystem, SubsystemDef};

/// Handles count in 16 bits.
const MOST: usize = 60_000;

/// What has been read so far. Reports and commands are read afterwards, because
/// they can refer to any parameter.
#[derive(Default)]
pub(super) struct Parts<'a> {
    pub subsystems: Vec<SubsystemDef>,
    pub apps: Vec<AppDef>,
    pub params: Vec<ParamDef>,
    pub scheduler: Option<App>,
    subsystem_nodes: Vec<Node<'a>>,
    /// Each app with its subsystem.
    pub app_nodes: Vec<(usize, Node<'a>)>,
    /// Subsystem, app and name of each parameter. The definitions cannot be asked
    /// yet, because their handles only work in a finished mission.
    names: Vec<(usize, usize, &'static str)>,
    /// Values that are worked out: place, subsystem, and the formula as text.
    formula_nodes: Vec<(usize, usize, Node<'a>, &'static str)>,
}

impl<'a> Parts<'a> {
    pub fn add_subsystem(&mut self, node: Node<'a>, header: &Header) {
        let about = ["link", "model", "firmware", "owner", "about"];
        node.allow(1, &["name", "origin", "hero"], &["link", "model", "firmware", "owner", "about", "app"]);
        let Some(key) = read_key(node) else { return };
        if self.subsystems.iter().any(|subsystem| subsystem.key.eq_ignore_ascii_case(key)) {
            node.complain(format!("There is already a subsystem \"{key}\""));
        }
        let [link, model, firmware, owner, about] =
            about.map(|name| node.child(name).and_then(Node::text).map_or("", keep));
        let origin = match node.property_text("origin") {
            None | Some("hardware") => Origin::Hardware,
            Some("simulator") => Origin::Simulator,
            Some("absent") => Origin::Absent,
            Some(_) => {
                node.complain("origin is \"hardware\", \"simulator\" or \"absent\"");
                Origin::Hardware
            }
        };
        let name = node.property_text("name").map_or(key, keep);
        let (subsystem, first) = (self.subsystems.len(), self.apps.len());
        // The leading parameter is known once all are read.
        self.subsystems.push(SubsystemDef {
            key,
            name,
            origin,
            link,
            model,
            firmware,
            owner,
            about,
            hero: Param::at(0),
        });
        self.subsystem_nodes.push(node);
        node.all("app").for_each(|app| self.add_app(subsystem, app, header));
        if self.apps.len() == first {
            node.complain(format!("Subsystem \"{key}\" has no app"));
        }
    }

    fn add_app(&mut self, subsystem: usize, node: Node<'a>, header: &Header) {
        node.allow(
            1,
            &["name", "apid", "mid", "base", "event-name", "scheduler"],
            &["services", "param", "report", "command", "event"],
        );
        let Some(key) = read_key(node) else { return };
        let siblings = self.app_nodes.iter().zip(&self.apps).filter(|((of, _), _)| *of == subsystem);
        if siblings.map(|(_, app)| app.key).any(|k| k.eq_ignore_ascii_case(key)) {
            node.complain(format!("This subsystem already has an app \"{key}\""));
        }
        if self.apps.len() >= MOST {
            return node.complain("The mission has too many apps");
        }
        let services = node.child("services").map(|list| {
            let numbers = list.words().filter_map(|entry| list.as_whole(entry, 1..=255));
            numbers.map(|n| n as u8).collect()
        });
        // A cFS message ID holds the APID in its last 11 bits.
        let mid = node.property_whole("mid", 0..=0xFFFF).map(|mid| mid & 0x7FF);
        let app = self.apps.len();
        self.apps.push(AppDef {
            subsystem: Subsystem::at(subsystem as u16),
            key,
            name: node.property_text("name").map_or(key, keep),
            apid: node.property_whole("apid", 0..=0x7FF).or(mid).unwrap_or(0) as u16,
            services: keep_all(services.unwrap_or_default()),
            base: node.property_whole("base", 0..=0xFFFF_FFFF).map(|n| n as u32),
            event_name: node.property_text("event-name").map(keep),
        });
        self.app_nodes.push((subsystem, node));
        if node.is_set("scheduler") && self.scheduler.replace(App::at(app as u16)).is_some() {
            node.complain("Only one app can be the scheduler");
        }
        node.all("param").for_each(|param| self.add_param(subsystem, app, param, header));
    }

    fn add_param(&mut self, subsystem: usize, app: usize, node: Node<'a>, header: &Header) {
        node.allow(
            1,
            &["name", "type", "unit", "decimals", "scale", "offset", "byte-order", "calc"],
            &["states", "warning", "alarm", "simulate"],
        );
        let Some(id) = read_key(node) else { return };
        if self.names.iter().any(|(u, _, name)| *u == subsystem && name.eq_ignore_ascii_case(id)) {
            node.complain(format!("This subsystem already has a parameter \"{id}\""));
        }
        if self.params.len() >= MOST {
            return node.complain("The mission has too many parameters");
        }
        let is_worked_out = node.has("calc");
        let encoding = match is_worked_out {
            true => {
                for name in ["type", "scale", "offset", "byte-order"].into_iter().filter(|name| node.has(name)) {
                    node.complain(format!("A value that is worked out is in no report, so it has no {name}"));
                }
                Encoding::named("f64")
            }
            false => read_encoding(node, header),
        };
        let Some(encoding) = encoding else { return };
        let (states, state_numbers) = node.child("states").map(|n| read_choices(n, encoding)).unwrap_or_default();
        let decimals = if encoding.is_whole_number() || !states.is_empty() { 0 } else { 2 };
        let simulate = node.child("simulate");
        simulate.iter().for_each(|n| n.allow(0, &["usual", "swing", "noise", "follow"], &[]));
        let simulated = |name| simulate.and_then(|n| n.property_number(name)).unwrap_or(0.0);
        self.params.push(ParamDef {
            app: App::at(app as u16),
            id,
            name: node.property_text("name").map_or(id, keep),
            eng: node.property_text("unit").map_or("", keep),
            decimals: node.property_whole("decimals", 0..=9).unwrap_or(decimals) as usize,
            encoding,
            formula: None,
            limits: read_limits(node),
            states,
            state_numbers,
            usual: simulated("usual"),
            swing: simulated("swing"),
            noise: simulated("noise"),
            tau: simulated("follow"),
        });
        self.names.push((subsystem, app, id));
        self.formula_nodes
            .extend(node.property_text("calc").map(|text| (self.params.len() - 1, subsystem, node, keep(text))));
    }

    /// Reads the formulas, once all parameters are known.
    pub fn read_formulas(&mut self) {
        for (place, subsystem, node, text) in self.formula_nodes.clone() {
            let find = |name: &str| {
                let found =
                    self.place_of(subsystem, name).ok_or_else(|| format!("There is no parameter \"{name}\""))?;
                // Each is worked out after those before it, so none can go in circles.
                let is_formula = self.formula_nodes.iter().any(|(other, ..)| *other == found);
                match is_formula && found >= place {
                    true => Err(format!("\"{name}\" is worked out later. Write it above this one")),
                    false => Ok(Param::at(found as u16)),
                }
            };
            match Formula::read(text, find) {
                Ok(formula) => {
                    if let Some(param) = self.params.get_mut(place) {
                        param.formula = Some(formula);
                    }
                }
                Err(problem) => node.complain(problem),
            }
        }
    }

    /// Settles which parameter leads each subsystem.
    pub fn choose_heroes(&mut self) {
        for (subsystem, node) in self.subsystem_nodes.clone().into_iter().enumerate() {
            let first = self.names.iter().position(|(of, ..)| *of == subsystem).map(|i| Param::at(i as u16));
            let chosen = node.property_text("hero").and_then(|name| self.param(node, subsystem, name));
            match (chosen.or(first), self.subsystems.get_mut(subsystem)) {
                (Some(hero), Some(subsystem)) => subsystem.hero = hero,
                _ => node.complain("The subsystem has no parameter"),
            }
        }
    }

    fn place_of(&self, subsystem: usize, name: &str) -> Option<usize> {
        let (subsystem, id) = match name.split_once('.') {
            Some((key, id)) => (self.subsystems.iter().position(|subsystem| subsystem.key == key)?, id),
            None => (subsystem, name),
        };
        self.names.iter().position(|(of, _, known)| *of == subsystem && *known == id)
    }

    /// Finds a parameter by its name, or by `SUBSYSTEM.NAME` for one of another subsystem.
    /// Complains if there is none.
    pub fn param(&self, node: Node, subsystem: usize, name: &str) -> Option<Param> {
        let found = self.place_of(subsystem, name);
        if found.is_none() {
            node.complain(format!("There is no parameter \"{name}\""));
        }
        found.map(|i| Param::at(i as u16))
    }

    /// The parameters of an app that can be in a report, in the order of the file.
    pub fn params_of(&self, app: usize) -> impl Iterator<Item = Param> {
        self.names
            .iter()
            .enumerate()
            .filter(move |(i, (_, of, _))| *of == app && !self.is_worked_out(*i))
            .map(|(i, _)| Param::at(i as u16))
    }

    fn is_worked_out(&self, place: usize) -> bool {
        self.formula_nodes.iter().any(|(own, ..)| *own == place)
    }

    /// Complains about a value that no packet can carry.
    pub fn check_is_sent(&self, node: Node, param: Param) {
        if self.is_worked_out(crate::mission::table::Key::index(param)) {
            node.complain("A value that is worked out cannot be in a report");
        }
    }

    pub fn encoding_of(&self, param: Param) -> Option<Encoding> {
        self.params.get(crate::mission::table::Key::index(param)).map(|def| def.encoding)
    }

    /// The first parameter of an app, or the one that leads its subsystem.
    pub fn main_param(&self, app: usize, subsystem: usize) -> Param {
        let hero = || self.subsystems.get(subsystem).map_or(Param::at(0), |subsystem| subsystem.hero);
        self.params_of(app).next().unwrap_or_else(hero)
    }
}

/// A name that people type in commands: letters, digits and underscores.
pub(super) fn read_key(node: Node) -> Option<&'static str> {
    let key = node.text()?;
    let is_word = key.starts_with(|c: char| c.is_ascii_alphabetic())
        && key.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    if !is_word {
        node.complain(format!("\"{key}\" is typed in commands, so it can only have letters, digits and _"));
        return None;
    }
    Some(keep(key))
}

/// `type`, `scale`, `offset` and `byte-order`.
pub(super) fn read_encoding(node: Node, header: &Header) -> Option<Encoding> {
    node.needs("type");
    let name = node.property_text("type")?;
    let Some(plain) = Encoding::named(name) else {
        node.complain(format!("\"{name}\" is not a type. Possible: u1 to u64, i1 to i64, f32, f64"));
        return None;
    };
    let scale = node.property_number("scale").unwrap_or(1.0);
    if scale == 0.0 {
        node.complain("scale cannot be 0");
        return None;
    }
    let chosen = is_little(node);
    if chosen == Some(true) && !plain.is_whole_bytes() {
        node.complain(format!("\"{name}\" does not fill whole bytes, so it cannot be little endian"));
    }
    let little = chosen.unwrap_or(header.is_little) && plain.is_whole_bytes();
    Some(Encoding { little, scale, offset: node.property_number("offset").unwrap_or(0.0), ..plain })
}

/// Names with their numbers: `"OFF" "ON"` count from 0, `OFF=0 ON=5` say them.
pub(super) fn read_choices(node: Node, encoding: Encoding) -> (&'static [&'static str], &'static [i64]) {
    let plain = node.texts();
    let numbered: Vec<_> = node.properties().collect();
    if plain.is_empty() == numbered.is_empty() {
        node.complain(format!("Write {0} \"OFF\" \"ON\" or {0} OFF=0 ON=1", node.kind()));
        return Default::default();
    }
    let numbers: Vec<i64> =
        numbered.iter().filter_map(|(_, entry)| node.as_whole(entry, i64::MIN..=i64::MAX)).collect();
    let names: Vec<&str> = if plain.is_empty() { numbered.iter().map(|(name, _)| *name).collect() } else { plain };
    for (i, name) in names.iter().enumerate() {
        if name.is_empty() || name.contains(|c: char| c.is_whitespace() || c == ';') {
            node.complain(format!("\"{name}\" is typed in commands, so it cannot have spaces"));
        }
        if names.iter().take(i).any(|other| other.eq_ignore_ascii_case(name)) {
            node.complain(format!("\"{name}\" is there twice"));
        }
    }
    if numbers.iter().enumerate().any(|(i, n)| numbers.iter().take(i).any(|other| other == n)) {
        node.complain("Two names have the same number");
    }
    let (low, high) = encoding.range();
    let used = if numbers.is_empty() { vec![0, names.len() as i64 - 1] } else { numbers.clone() };
    if used.iter().any(|n| (*n as f64) < low || *n as f64 > high) {
        node.complain(format!("Its type holds numbers from {low} to {high}"));
    }
    let numbers = if numbers.iter().zip(0..).all(|(n, i)| *n == i) { vec![] } else { numbers };
    (keep_all(names.into_iter().map(keep).collect()), keep_all(numbers))
}

/// Low alarm, low warning, high warning, high alarm.
fn read_limits(node: Node) -> [f64; 4] {
    let pair = |name| {
        let Some(limit) = node.child(name) else { return [NOT_SET; 2] };
        limit.allow(2, &["low", "high"], &[]);
        let both: Vec<f64> = limit.words().filter_map(|entry| limit.as_number(entry)).collect();
        match both[..] {
            [low, high] => [low, high],
            [] => ["low", "high"].map(|name| limit.property_number(name).unwrap_or(NOT_SET)),
            _ => {
                limit.complain(format!("Write {0} 24 32, {0} low=24 or {0} high=32", limit.kind()));
                [NOT_SET; 2]
            }
        }
    };
    let ([low_warning, high_warning], [low_alarm, high_alarm]) = (pair("warning"), pair("alarm"));
    let limits = [low_alarm, low_warning, high_warning, high_alarm];
    let set: Vec<f64> = limits.into_iter().filter(|limit| !limit.is_nan()).collect();
    if !set.is_sorted() {
        node.complain("The limits must rise from low alarm over low and high warning to high alarm");
    }
    limits
}
