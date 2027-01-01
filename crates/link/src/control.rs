//! Who has control. One person or device commands at a time, all others look on.

use std::io;

use crate::protocol::{Body, Parts, confused};

/// Who could have control, and who has it. The same for every screen.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Control {
    /// Number of whoever has it. 0 if whoever commands first gets it.
    pub holder: u64,
    pub people: Vec<Person>,
}

/// Someone who has signed in, or a device if nobody has to.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Person {
    /// Never 0.
    pub id: u64,
    pub name: String,
    /// Has a screen open.
    pub is_there: bool,
    pub asks: bool,
}

/// What someone wants to do about control.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Wish {
    /// Under this name from now on. Only without users, who have names already.
    CallMe(String),
    Ask,
    /// Does not ask any more.
    Withdraw,
    /// Without asking. Not for everyone.
    Take,
    /// Hands it over. 0 gives it back to the computer of the server, or to
    /// whoever commands next if there are users.
    Give(u64),
    /// Says no to someone who asks.
    Refuse(u64),
}

impl Control {
    pub fn find(&self, id: u64) -> Option<&Person> {
        self.people.iter().find(|person| person.id == id)
    }

    /// Whether whoever has this number may command. 0 is nobody.
    pub fn is_with(&self, id: u64) -> bool {
        id != 0 && (self.holder == id || self.holder == 0)
    }

    pub(crate) fn write(&self, body: &mut Body) {
        body.number(self.holder);
        body.number(self.people.len() as u64);
        for person in &self.people {
            body.number(person.id);
            body.bytes(person.name.as_bytes());
            body.number(person.is_there.into());
            body.number(person.asks.into());
        }
    }

    pub(crate) fn read(parts: &mut Parts) -> io::Result<Control> {
        let (holder, count) = (parts.number()?, parts.number()?);
        let mut person = || {
            Ok(Person {
                id: parts.number()?,
                name: parts.text()?,
                is_there: parts.number()? == 1,
                asks: parts.number()? == 1,
            })
        };
        // Ends at the first that is missing, whatever the count claims.
        let people = (0..count).map(|_| person()).collect::<io::Result<_>>()?;
        Ok(Control { holder, people })
    }
}

impl Wish {
    pub(crate) fn write(&self, body: &mut Body) {
        let (kind, id, name) = match self {
            Wish::CallMe(name) => (0, 0, name.as_str()),
            Wish::Ask => (1, 0, ""),
            Wish::Withdraw => (2, 0, ""),
            Wish::Take => (3, 0, ""),
            Wish::Give(id) => (4, *id, ""),
            Wish::Refuse(id) => (5, *id, ""),
        };
        body.number(kind);
        body.number(id);
        body.bytes(name.as_bytes());
    }

    pub(crate) fn read(parts: &mut Parts) -> io::Result<Wish> {
        let (kind, id, name) = (parts.number()?, parts.number()?, parts.text()?);
        Ok(match kind {
            0 => Wish::CallMe(name),
            1 => Wish::Ask,
            2 => Wish::Withdraw,
            3 => Wish::Take,
            4 => Wish::Give(id),
            5 => Wish::Refuse(id),
            _ => return Err(confused()),
        })
    }
}
