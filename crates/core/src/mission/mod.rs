//! The mission database: what the spacecraft consists of.
//!
//! [`Unit`], [`App`], [`Param`], [`Report`] and [`Command`] are small handles. They can be
//! copied freely and give direct access to their definition: `param.name`,
//! `param.app.unit.key`. A handle always points at an existing definition.
//!
//! The definitions are read from a mission file, see [`file`]. A thread works on
//! one mission, the demonstration if no other was chosen with [`install`].

mod command;
pub mod demo;
mod encoding;
pub mod event_text;
pub mod file;
pub mod folder;
mod layout;
pub mod messages;
mod param;
mod report;
mod standards;
mod table;

use std::cell::Cell;
use std::collections::HashMap;
use std::net::IpAddr;
use std::sync::{LazyLock, OnceLock};

use firstbeep_proto::{Capabilities, MessageKey, PacketStandard, Severity, Standard};

pub use command::{ArgDef, ArgKind, Command, CommandDef, Operation, ScheduleOperation};
pub use encoding::{Encoding, NumberKind};
pub use layout::Layout;
pub use param::{Health, NOT_SET, Param, ParamDef};
pub use report::{Contents, Report, ReportDef, Slot};
pub use table::Table;

/// Everything a mission file says. It lives as long as the program, so that
/// handles and names can be passed around freely.
pub struct Mission {
    pub name: &'static str,
    pub standard: Standard,
    /// Packets as this mission tailors its standard.
    packets: &'static dyn PacketStandard,
    units: Vec<UnitDef>,
    apps: Vec<AppDef>,
    params: Vec<ParamDef>,
    reports: Vec<ReportDef>,
    commands: Vec<CommandDef>,
    events: Vec<EventDef>,
    /// Events are numbered after the parameter they are about. Only the
    /// demonstration does this.
    events_by_param: bool,
    /// App that holds time-tagged commands until they are due.
    pub scheduler: Option<App>,
    pub procedures: Vec<Procedure>,
    pub link: Option<LinkDef>,
    /// What the failure codes of command reports mean.
    pub failures: Vec<(u16, &'static str)>,
    report_index: ReportIndex,
}

/// Reports by their key, for each standard. Made when it is first needed.
type ReportIndex = [OnceLock<HashMap<MessageKey, Report>>; Standard::ALL.len()];

impl Mission {
    /// The report with this key in the standard in use.
    pub fn report(&self, key: &MessageKey) -> Option<Report> {
        let standard = standard();
        let index = self.report_index.get(standard as usize)?;
        let all = || Report::all().map(|report| (standards::profile_of(standard).report_key(report), report)).collect();
        index.get_or_init(all).get(key).copied()
    }

    /// The event of an app with this ID.
    pub fn event(&self, app: Option<App>, id: u32) -> Option<&EventDef> {
        self.events.iter().find(|e| e.id == id && app.is_none_or(|app| e.app == app))
    }
}

/// An event that an app can send.
pub struct EventDef {
    pub app: App,
    pub id: u32,
    pub name: &'static str,
    /// For a standard whose packets do not say how serious an event is.
    pub severity: Option<(Severity, &'static str)>,
    /// Parameter to look at.
    pub shows: Option<Param>,
    /// Its text and the arguments that belong into it, if the packet has only
    /// these.
    pub text: Option<(&'static str, &'static [ArgDef])>,
}

/// A test procedure: steps in the language of the command box.
pub struct Procedure {
    pub id: &'static str,
    pub name: &'static str,
    pub requirement: &'static str,
    pub unit: Unit,
    pub script: &'static str,
}

/// How to reach the spacecraft.
#[derive(Clone, PartialEq, Debug)]
pub struct LinkDef {
    pub ip: IpAddr,
    /// Telemetry arrives here.
    pub tm_port: u16,
    /// Commands go here.
    pub tc_port: u16,
    /// Packets that are sent once the link is up.
    pub on_start: Vec<Vec<u8>>,
    /// Send them again while the spacecraft is silent.
    pub starts_again: bool,
}

static DEMO: LazyLock<&'static Mission> = LazyLock::new(demo::load);

thread_local! {
    static MISSION: Cell<Option<&'static Mission>> = const { Cell::new(None) };
    static STANDARD: Cell<Option<Standard>> = const { Cell::new(None) };
}

/// The mission this thread works on.
pub fn mission() -> &'static Mission {
    // Asked for with every name and value, so the usual case comes first.
    match MISSION.get() {
        Some(mission) => mission,
        None => {
            MISSION.set(Some(*DEMO));
            *DEMO
        }
    }
}

/// Chooses the mission. Called once per thread, before anything else: handles
/// of another mission would mean something different afterwards.
pub fn install(mission: &'static Mission) {
    MISSION.set(Some(mission));
    STANDARD.set(None);
}

/// Defines a handle for the entries of one list of a mission.
macro_rules! handle {
    ($(#[$doc:meta])* $handle:ident for $definition:ident in $list:ident) => {
        $(#[$doc])*
        #[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
        pub struct $handle(u16);

        impl $handle {
            /// Only the mission itself creates handles, so that each one points
            /// at an existing entry.
            pub(in crate::mission) const fn at(index: u16) -> Self {
                $handle(index)
            }
            pub fn all() -> impl DoubleEndedIterator<Item = Self> + Clone {
                (0..crate::mission::mission().$list.len() as u16).map($handle::at)
            }
        }

        impl crate::mission::table::Key for $handle {
            fn index(self) -> usize {
                usize::from(self.0)
            }
            fn count() -> usize {
                crate::mission::mission().$list.len()
            }
        }

        impl std::ops::Deref for $handle {
            type Target = $definition;
            /// Cannot fail: handles are only made for existing entries, see `at`.
            #[expect(clippy::indexing_slicing, reason = "handles are only made for existing entries, see `at`")]
            fn deref(&self) -> &$definition {
                &crate::mission::mission().$list[usize::from(self.0)]
            }
        }
    };
}
use handle;

/// Whether a unit is real. Shown everywhere, so that nobody takes simulated
/// data for a result.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Origin {
    Hardware,
    Simulator,
    Absent,
}

impl Origin {
    pub fn label(self) -> &'static str {
        match self {
            Origin::Hardware => "Hardware",
            Origin::Simulator => "Simulator",
            Origin::Absent => "Not connected",
        }
    }
}

pub struct UnitDef {
    pub key: &'static str,
    pub name: &'static str,
    pub origin: Origin,
    pub link: &'static str,
    pub model: &'static str,
    pub firmware: &'static str,
    pub owner: &'static str,
    pub about: &'static str,
    /// Parameter shown first on the unit page and on its bench card.
    pub hero: Param,
}

handle! {
    /// Hardware with one link: a subsystem on the bench.
    Unit for UnitDef in units
}

impl Unit {
    pub fn by_key(key: &str) -> Option<Unit> {
        Unit::all().find(|u| u.key.eq_ignore_ascii_case(key))
    }

    pub fn apps(self) -> impl Iterator<Item = App> {
        App::all().filter(move |a| a.unit == self)
    }

    pub fn has_several_apps(self) -> bool {
        self.apps().count() > 1
    }

    pub fn params(self) -> impl Iterator<Item = Param> {
        Param::all().filter(move |p| p.app.unit == self)
    }
}

impl std::fmt::Debug for Unit {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str(self.key)
    }
}

pub struct AppDef {
    pub unit: Unit,
    pub key: &'static str,
    pub name: &'static str,
    /// PUS: its APID. cFS: the APID of its commands. F´: not used.
    pub apid: u16,
    /// PUS services it provides.
    pub services: &'static [u8],
    /// F´: base ID of the component, where the dictionary gives one.
    pub base: Option<u32>,
    /// cFS: the name it signs its events with.
    pub event_name: Option<&'static str>,
}

handle! {
    /// Software that packets, commands, parameters and events belong to. The
    /// first app listed for a unit is its main one.
    App for AppDef in apps
}

impl App {
    /// `EPS` for a unit with one app, `EPS PCU` otherwise.
    pub fn label(self) -> String {
        if self.unit.has_several_apps() { format!("{} {}", self.unit.key, self.key) } else { self.unit.key.into() }
    }

    pub fn params(self) -> impl Iterator<Item = Param> {
        Param::all().filter(move |p| p.app == self)
    }

    /// The unit's leading parameter if this app has it, otherwise its first.
    pub fn hero(self) -> Param {
        let hero = self.unit.hero;
        if hero.app == self { hero } else { self.params().next().unwrap_or(hero) }
    }
}

impl std::fmt::Debug for App {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{}.{}", self.unit.key, self.key)
    }
}

/// Which units and apps a list shows.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Scope {
    pub unit: Option<Unit>,
    pub app: Option<App>,
}

impl Scope {
    pub fn of_app(app: App) -> Scope {
        Scope { unit: Some(app.unit), app: app.unit.has_several_apps().then_some(app) }
    }

    pub fn includes(self, app: App) -> bool {
        match (self.app, self.unit) {
            (Some(only), _) => only == app,
            (None, Some(unit)) => app.unit == unit,
            (None, None) => true,
        }
    }

    /// Packets from an unknown app show only when nothing is filtered.
    pub fn includes_any(self, app: Option<App>) -> bool {
        app.map_or(self == Scope::default(), |a| self.includes(a))
    }
}

/// The packet standard in use.
pub fn standard() -> Standard {
    STANDARD.get().unwrap_or(mission().standard)
}

/// Encodes and decodes packets of [`standard`].
pub fn packets() -> &'static dyn PacketStandard {
    let (standard, mission) = (standard(), mission());
    if standard == mission.standard { mission.packets } else { standard.packets() }
}

/// What can be done: what the standard offers and this mission uses.
pub fn capabilities() -> Capabilities {
    let can = packets().capabilities();
    Capabilities { schedule: can.schedule && mission().scheduler.is_some(), ..can }
}

/// Shows the demonstration in another standard. Called once, before anything
/// else: data received so far would be read wrongly afterwards. Each test has a
/// thread, and therefore a choice, of its own.
pub fn use_standard(standard: Standard) {
    STANDARD.set(Some(standard));
}

#[cfg(test)]
mod tests {
    use super::demo::{apps, units};
    use super::*;

    #[test]
    fn every_unit_has_apps_and_every_app_has_parameters() {
        assert!(Unit::all().all(|u| u.apps().next().is_some() && u.hero.app.unit == u));
        assert!(App::all().all(|a| a.params().next().is_some() && a.hero().app.unit == a.unit));
        assert_eq!((apps::PCU.label().as_str(), apps::TRX.label().as_str()), ("EPS PCU", "COM"));
    }

    #[test]
    fn parameter_ids_are_unique_within_a_unit() {
        for param in Param::all() {
            assert_eq!(Param::by_path(&param.path()), Some(param));
        }
    }

    #[test]
    fn scopes_narrow_from_unit_to_app() {
        let eps = Scope { unit: Some(units::EPS), app: None };
        assert_eq!(App::all().filter(|a| eps.includes(*a)).count(), 2);
        assert_eq!(App::all().filter(|a| Scope::of_app(apps::BAT).includes(*a)).collect::<Vec<_>>(), [apps::BAT]);
        assert!(App::all().all(|a| Scope::default().includes(a)) && !eps.includes_any(None));
    }
}
