use super::kind::{Kind, Size};
use crate::mission::{Command, Param, Subsystem};

/// As far back as the charts reach.
pub const MOST_MINUTES: u16 = (crate::limits::HISTORY_SECONDS / 60) as u16;

/// A card on the Bench page.
#[derive(Clone, PartialEq, Debug)]
pub struct Card {
    pub kind: Kind,
    pub size: Size,
    pub params: Vec<Param>,
    /// How far it looks back. For orbits, how long one takes.
    pub minutes: u16,
    pub command: Option<Command>,
}

impl Card {
    /// One as it is offered first. None if this mission has nothing to show on it.
    pub fn new(kind: Kind) -> Option<Card> {
        let spec = kind.spec();
        let card = Card { kind, size: spec.size, params: vec![], minutes: spec.minutes.unwrap_or(0), command: None };
        card.completed()
    }

    /// The same with what was chosen, where that is possible.
    pub fn completed(mut self) -> Option<Card> {
        let spec = self.kind.spec();
        let (least, most) = spec.params;
        let mut params: Vec<Param> = vec![];
        for param in self.params.iter().copied().filter(|param| spec.fits.takes(*param)) {
            if !params.contains(&param) && params.len() < most {
                params.push(param);
            }
        }
        // The leading parameters are the most interesting ones. Some are offered where
        // none was chosen, or none that fits.
        let wanted = if params.is_empty() { least.max(most.min(4)) } else { least };
        let heroes = Subsystem::all().map(|subsystem| subsystem.hero);
        for param in heroes.chain(Param::all()).filter(|param| spec.fits.takes(*param)) {
            if params.len() >= wanted {
                break;
            }
            if !params.contains(&param) {
                params.push(param);
            }
        }
        if params.len() < least {
            return None;
        }
        self.params = params;
        self.minutes = spec.minutes.map_or(0, |_| self.minutes.clamp(1, MOST_MINUTES));
        self.command = match spec.has_command {
            true => Some(self.command.or_else(|| Command::all().next())?),
            false => None,
        };
        Some(self)
    }

    /// As someone wrote it down. Nothing takes the place of a parameter that is gone or
    /// does not fit: the card says so instead of showing another one.
    pub(super) fn written(mut self) -> Option<Card> {
        let spec = self.kind.spec();
        let mut params: Vec<Param> = vec![];
        for param in &self.params {
            if !params.contains(param) {
                params.push(*param);
            }
        }
        let fitting: Vec<Param> = params.iter().copied().filter(|param| spec.fits.takes(*param)).collect();
        if fitting.len() >= spec.params.0.max(1) {
            return Card { params: fitting, ..self }.completed();
        }
        params.truncate(spec.params.1);
        self.params = params;
        self.minutes = spec.minutes.map_or(0, |_| self.minutes.clamp(1, MOST_MINUTES));
        Some(self)
    }

    /// Of a subsystem, as the page has one for each unless someone chose.
    pub fn of_subsystem(subsystem: Subsystem) -> Card {
        let minutes = Kind::Value.spec().minutes.unwrap_or(0);
        Card { kind: Kind::Value, size: Size::S, params: vec![subsystem.hero], minutes, command: None }
    }

    pub fn tiles() -> Card {
        Card { kind: Kind::Tiles, size: Size::L, params: vec![], minutes: 0, command: None }
    }
}
