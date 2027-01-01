//! Who has control, as this screen knows it, and asking for it.

use firstbeep_link::control::{Control, Wish};
use firstbeep_link::web::FromScreen;

use super::{LINK, Link, TEST_TAG, tell_unsent};
use crate::state::storage;

/// Under which name this browser is known, if nobody has to sign in.
const NAME: &str = "name";

/// Where asking for control has got to.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Asked {
    /// The server has not confirmed it yet.
    Sent,
    /// The holder can see it.
    Shown,
}

/// Does something about control. The server tells every screen what came of it.
pub fn wish(wish: Wish) {
    let is_unsent = LINK.with_borrow_mut(|link| {
        match &wish {
            Wish::Ask => link.asked = Some(Asked::Sent),
            Wish::Withdraw => link.asked = None,
            _ => {}
        }
        !link.wish(wish)
    });
    tell_unsent(is_unsent);
}

/// The name that a person has given this browser. Empty if none.
pub fn my_name() -> String {
    storage::load(NAME).unwrap_or_default()
}

pub fn call_me(name: &str) {
    storage::save(NAME, name.trim());
    if !name.trim().is_empty() {
        wish(Wish::CallMe(name.into()));
    }
}

impl Link {
    fn wish(&self, wish: Wish) -> bool {
        self.socket.as_ref().is_some_and(|socket| socket.send(&FromScreen::Control { tag: TEST_TAG, wish }))
    }

    /// After connecting. The server forgets names and questions of those who leave.
    pub(super) fn introduce(&mut self) {
        let Some(welcome) = self.welcome.as_ref().filter(|welcome| welcome.me != 0) else { return };
        let name = my_name();
        if welcome.user.is_empty() && !name.is_empty() {
            self.wish(Wish::CallMe(name));
        }
        if self.asked.is_some() {
            self.wish(Wish::Ask);
        }
    }

    /// Tells the user what has changed for them.
    pub(super) fn control_is(&mut self, control: Control) {
        let Some(me) = self.welcome.as_ref().map(|welcome| welcome.me).filter(|me| *me != 0) else {
            self.control = control;
            return;
        };
        let holder = control.find(control.holder).map_or("Nobody", |holder| holder.name.as_str());
        let (had, has) = (self.control.is_with(me), control.is_with(me));
        let asks = control.find(me).is_some_and(|person| person.asks);
        let message = match self.asked {
            _ if !had && has && control.holder == 0 => Some("Control is free. Whoever commands first gets it".into()),
            _ if !had && has => Some("You have control now".into()),
            _ if had && !has => Some(format!("{holder} has control now")),
            Some(Asked::Shown) if !asks && !has => Some(format!("{holder} keeps control")),
            _ => None,
        };
        self.asked = match self.asked {
            _ if has => None,
            Some(_) if asks => Some(Asked::Shown),
            Some(Asked::Shown) => None,
            other => other,
        };
        if message.is_some() {
            self.message = message;
        }
        self.control = control;
    }
}
