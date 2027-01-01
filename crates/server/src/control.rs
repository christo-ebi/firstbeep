//! Who has control: one person or device at a time. `access` says who may have
//! it at all.
//!
//! It only moves when someone hands it over, or when someone who may takes it.
//! Not when a connection breaks: whoever has it still has it when they are back,
//! also after a restart of the server.
//!
//! Without users, it belongs to this computer unless it was given away. With
//! users, it is free unless someone has it, and whoever commands first gets it.

use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use firstbeep_core::source::note_bytes;
use firstbeep_link::RecordKind;
use firstbeep_link::control::{Control, Person, Wish};
use firstbeep_link::web::ToScreen;
use firstbeep_users::{fingerprint, write_private};

use crate::access::{HOME, Visitor};
use crate::hub::Hub;

const HOME_NAME: &str = "FirstBeep computer";
const LONGEST_NAME: usize = 40;

/// Someone who could have control. The key tells them from all others, and
/// never leaves the server.
#[derive(Clone, PartialEq, Eq, Debug)]
struct Holder {
    key: String,
    name: String,
}

struct Seated {
    who: Holder,
    /// They can have several screens.
    screens: usize,
    asks: bool,
}

/// Locked before anything in the hub, never after it.
#[derive(Default)]
pub struct Desk {
    inner: Mutex<Inner>,
    /// Held while the file is written, so that an older state never replaces a newer one.
    saving: Mutex<()>,
}

#[derive(Default)]
struct Inner {
    holder: Option<Holder>,
    seated: Vec<Seated>,
    has_users: bool,
    /// What this computer is called, if a person has said so.
    home_name: Option<String>,
    /// Where the holder is kept.
    file: Option<PathBuf>,
}

fn lock<T>(what: &Mutex<T>) -> MutexGuard<'_, T> {
    what.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The number under which screens know someone. The same after a restart.
fn id_of(key: &str) -> u64 {
    let start = fingerprint(key);
    let number = start.get(..15).and_then(|digits| u64::from_str_radix(digits, 16).ok());
    number.unwrap_or_default().max(1)
}

/// A screen of someone. They have left when all of them are dropped.
pub struct Seat {
    hub: Arc<Hub>,
    key: String,
}

impl Drop for Seat {
    fn drop(&mut self) {
        self.hub.change_control(|inner| {
            inner.seated.iter_mut().filter(|one| one.who.key == self.key).for_each(|one| one.screens -= 1);
            inner.seated.retain(|one| one.screens > 0);
        });
    }
}

impl Desk {
    /// From now on, who has control is kept in this file.
    pub fn keep_in(&self, file: PathBuf) {
        let mut inner = lock(&self.inner);
        let text = std::fs::read_to_string(&file).unwrap_or_default();
        let holder = text.trim_end().split_once('\n').filter(|(key, name)| !key.is_empty() && !name.is_empty());
        inner.holder = holder.map(|(key, name)| Holder { key: key.into(), name: name.into() });
        inner.file = Some(file);
    }

    pub fn is_with(&self, visitor: &Visitor) -> bool {
        lock(&self.inner).is_with(visitor)
    }

    /// Under which name to record what someone does. Empty for this computer,
    /// unless a person has given it a name.
    pub fn signature(&self, visitor: &Visitor) -> String {
        if !visitor.is_device() {
            return visitor.name.clone();
        }
        let inner = lock(&self.inner);
        if visitor.key == HOME {
            return inner.home_name.clone().unwrap_or_default();
        }
        inner.seated.iter().find(|one| one.who.key == visitor.key).map(|one| one.who.name.clone()).unwrap_or_default()
    }

    /// Why someone who may have control cannot command right now.
    pub fn refusal(&self) -> String {
        format!("{} has control", lock(&self.inner).holder_name())
    }

    pub fn state(&self) -> Control {
        lock(&self.inner).state()
    }

    /// The number of someone, or 0 if they can never have control.
    pub fn id(visitor: &Visitor) -> u64 {
        if visitor.key.is_empty() || !visitor.may_command() { 0 } else { id_of(&visitor.key) }
    }

    /// Writes down who has control, on a thread of its own, because the disk can be slow.
    fn save(hub: &Arc<Hub>) {
        let hub = hub.clone();
        let work = move || {
            let _one_at_a_time = lock(&hub.control.saving);
            let (file, text) = {
                let inner = lock(&hub.control.inner);
                let line = |holder: &Holder| format!("{}\n{}\n", holder.key, holder.name);
                (inner.file.clone(), inner.holder.as_ref().map(line).unwrap_or_default())
            };
            if let Some(file) = file
                && let Err(problem) = write_private(&file, &text)
            {
                eprintln!("{}: {problem}. After a restart, someone else may have control", file.display());
            }
        };
        let _ = std::thread::Builder::new().name("control".into()).spawn(work);
    }
}

impl Inner {
    fn is_with(&self, visitor: &Visitor) -> bool {
        match &self.holder {
            Some(holder) => holder.key == visitor.key,
            None => visitor.key == HOME || !visitor.is_device(),
        }
    }

    fn home(&self) -> Holder {
        Holder { key: HOME.into(), name: self.home_name.clone().unwrap_or(HOME_NAME.into()) }
    }

    fn holder_name(&self) -> String {
        match &self.holder {
            Some(holder) => holder.name.clone(),
            None if self.has_users => "Nobody".into(),
            None => self.home().name,
        }
    }

    fn state(&self) -> Control {
        let person = |who: &Holder, one: Option<&Seated>| Person {
            id: id_of(&who.key),
            name: who.name.clone(),
            is_there: one.is_some(),
            asks: one.is_some_and(|one| one.asks),
        };
        let mut people: Vec<Person> = self.seated.iter().map(|one| person(&one.who, Some(one))).collect();
        // Those that control can be given back to, or is with, are listed while they are away as well.
        let home = (!self.has_users).then(|| self.home());
        for away in home.iter().chain(&self.holder) {
            if !people.iter().any(|known| known.id == id_of(&away.key)) {
                people.push(person(away, None));
            }
        }
        let holder = self.holder.as_ref().or(home.as_ref()).map_or(0, |holder| id_of(&holder.key));
        Control { holder, people }
    }

    /// Nobody else has this name, so that control is not given to the wrong one.
    fn free_name(&self, key: &str, wanted: &str) -> String {
        let is_free = |name: &str| {
            let others = self.seated.iter().map(|one| &one.who).chain(&self.holder);
            let home = self.home();
            let mut others = others.chain((key != HOME).then_some(&home));
            !others.any(|other| other.key != key && other.name.eq_ignore_ascii_case(name))
        };
        let numbered = |number: usize| if number < 2 { wanted.into() } else { format!("{wanted} {number}") };
        (1..=self.seated.len() + 3).map(numbered).find(|name| is_free(name)).unwrap_or_else(|| wanted.into())
    }

    fn rename(&mut self, key: &str, wanted: &str) {
        let name = self.free_name(key, wanted);
        if key == HOME {
            self.home_name = (name != HOME_NAME).then(|| name.clone());
        }
        let known = self.seated.iter_mut().map(|one| &mut one.who).chain(&mut self.holder);
        known.filter(|who| who.key == key).for_each(|who| who.name.clone_from(&name));
    }

    /// None is this computer, or nobody if there are users.
    fn hand_to(&mut self, next: Option<Holder>) {
        let next = next.filter(|next| next.key != HOME);
        let key = next.as_ref().map_or(HOME, |next| next.key.as_str());
        self.seated.iter_mut().filter(|one| one.who.key == key).for_each(|one| one.asks = false);
        self.holder = next;
    }

    fn carry_out(&mut self, visitor: &Visitor, wish: Wish) -> Result<(), String> {
        let find = |inner: &Inner, id: u64| inner.seated.iter().position(|one| id_of(&one.who.key) == id);
        let mine = self.seated.iter().position(|one| one.who.key == visitor.key).ok_or("This screen cannot command")?;
        let has_it = self.is_with(visitor);
        match wish {
            Wish::CallMe(name) if visitor.is_device() => {
                let name = tidy(&name);
                if !name.is_empty() {
                    self.rename(&visitor.key, &name);
                }
            }
            Wish::CallMe(_) => {}
            Wish::Ask if has_it => {}
            Wish::Ask | Wish::Withdraw => {
                self.seated.get_mut(mine).into_iter().for_each(|one| one.asks = wish == Wish::Ask);
            }
            Wish::Take if has_it || visitor.may_take_control() => {
                let who = self.seated.get(mine).map(|one| one.who.clone());
                self.hand_to(who);
            }
            Wish::Take => return Err(format!("{} has control. Ask for it", self.holder_name())),
            Wish::Give(_) | Wish::Refuse(_) if !has_it => {
                return Err(format!("{} has control by now", self.holder_name()));
            }
            Wish::Refuse(id) => {
                if let Some(one) = find(self, id).and_then(|at| self.seated.get_mut(at)) {
                    one.asks = false;
                }
            }
            Wish::Give(0) => self.hand_to(None),
            // Whether or not anyone sits there.
            Wish::Give(id) if !self.has_users && id == id_of(HOME) => self.hand_to(None),
            Wish::Give(id) => {
                let next = find(self, id).and_then(|at| self.seated.get(at)).map(|one| one.who.clone());
                self.hand_to(Some(next.ok_or("They are not connected any more, so you still have control")?));
            }
        }
        Ok(())
    }
}

/// Names go into lists and into the recording, so they are short and one line.
fn tidy(name: &str) -> String {
    let plain: String = name.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
    let short: String = plain.trim().chars().take(LONGEST_NAME).collect();
    short.trim_end().into()
}

impl Hub {
    /// Changes something about control. All screens are told, in the order of
    /// the changes, and the recording says when it has moved.
    fn change_control<T>(self: &Arc<Self>, change: impl FnOnce(&mut Inner) -> T) -> T {
        let mut inner = lock(&self.control.inner);
        let (before, name, holder) = (inner.state(), inner.holder_name(), inner.holder.clone());
        let result = change(&mut inner);
        let after = inner.state();
        if after != before {
            self.tell_screens(&ToScreen::Control(after.clone()));
        }
        if after.holder != before.holder {
            let text = match (before.holder, after.holder) {
                (0, _) => format!("{} has control", inner.holder_name()),
                (_, 0) => format!("{name} has let go of control"),
                _ => format!("Control went from {name} to {}", inner.holder_name()),
            };
            println!("{text}");
            self.write(RecordKind::Note, note_bytes(None, &text));
        }
        if inner.holder != holder {
            Desk::save(self);
        }
        result
    }

    /// Someone has opened a screen. None if they can never have control.
    /// `name` is for a device, which has none of its own.
    pub fn sit_down(self: &Arc<Self>, visitor: &Visitor, name: &str) -> Option<Seat> {
        if Desk::id(visitor) == 0 {
            return None;
        }
        let key = visitor.key.clone();
        self.change_control(|inner| {
            if let Some(one) = inner.seated.iter_mut().find(|one| one.who.key == key) {
                one.screens += 1;
                return;
            }
            let known = inner.holder.as_ref().filter(|holder| holder.key == key).map(|holder| holder.name.clone());
            let name = match known {
                _ if !visitor.is_device() => visitor.name.clone(),
                _ if key == HOME => inner.home().name,
                Some(known) => known,
                None => inner.free_name(&key, name),
            };
            inner.seated.push(Seated { who: Holder { key: key.clone(), name }, screens: 1, asks: false });
        });
        Some(Seat { hub: self.clone(), key })
    }

    pub fn wish(self: &Arc<Self>, visitor: &Visitor, wish: Wish) -> Result<(), String> {
        self.change_control(|inner| inner.carry_out(visitor, wish))
    }

    /// Someone who has signed in commands while nobody has control, so they get
    /// it. False if somebody else was quicker.
    pub fn claim(self: &Arc<Self>, visitor: &Visitor) -> bool {
        let is_free = lock(&self.control.inner).holder.is_none();
        if is_free && !visitor.is_device() && !visitor.key.is_empty() {
            self.change_control(|inner| {
                if inner.holder.is_none() {
                    inner.hand_to(Some(Holder { key: visitor.key.clone(), name: visitor.name.clone() }));
                }
            });
        }
        self.control.is_with(visitor)
    }

    /// Looks whether whoever has control may still have it. `may_have` answers
    /// that for a key.
    pub fn check_control(self: &Arc<Self>, has_users: bool, may_have: impl Fn(&str) -> bool) {
        let needs_change = {
            let inner = lock(&self.control.inner);
            inner.has_users != has_users || inner.holder.as_ref().is_some_and(|holder| !may_have(&holder.key))
        };
        if needs_change {
            self.change_control(|inner| {
                inner.has_users = has_users;
                inner.holder.take_if(|holder| !may_have(&holder.key));
            });
        }
    }
}

/// What to call a device until someone gives it a name, by what its browser says.
pub fn device_name(browser: &str) -> &'static str {
    let names = [
        ("iPhone", "iPhone"),
        ("iPad", "iPad"),
        ("Android", "Android device"),
        ("Windows", "Windows computer"),
        ("Macintosh", "Mac"),
        ("CrOS", "Chromebook"),
        ("Linux", "Linux computer"),
    ];
    names.iter().find(|(sign, _)| browser.contains(sign)).map_or("Another device", |(_, name)| name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_short_plain_and_never_the_same() {
        assert_eq!(tidy("  Ann\nB\u{7} "), "Ann B");
        assert_eq!(tidy(&"x".repeat(99)).len(), LONGEST_NAME);
        let mut inner = Inner::default();
        let sit = |inner: &mut Inner, key: &str, name: &str| {
            let name = inner.free_name(key, name);
            inner.seated.push(Seated { who: Holder { key: key.into(), name }, screens: 1, asks: false });
        };
        for key in ["a", "b", "c"] {
            sit(&mut inner, key, "iPhone");
        }
        sit(&mut inner, "d", "firstbeep COMPUTER");
        let names: Vec<_> = inner.seated.iter().map(|one| one.who.name.as_str()).collect();
        assert_eq!(names, ["iPhone", "iPhone 2", "iPhone 3", "firstbeep COMPUTER 2"]);
        inner.rename("a", "Ann");
        inner.rename("a", "Ann");
        assert_eq!(inner.seated[0].who.name, "Ann");
        assert!(id_of("a") != id_of("b") && id_of("a") == id_of("a"));
        assert_eq!(device_name("Mozilla/5.0 (Linux; Android 15; Pixel)"), "Android device");
    }
}
