//! Who has signed in. Kept in a file next to the users, so that a restart of the
//! server signs nobody out. Tokens are not kept, only their fingerprints.

use std::collections::HashMap;

use firstbeep_users::{User, Users, fingerprint};

use super::SECOND;

/// A session ends after this time without use.
const UNUSED: i64 = 12 * 3600 * SECOND;
/// The ones that were not used for longest make room for new ones.
const MOST: usize = 1_000;

#[derive(Default)]
pub struct Sessions {
    by_key: HashMap<String, Session>,
    has_changed: bool,
}

#[derive(Clone, PartialEq, Debug)]
struct Session {
    user: String,
    /// Fingerprint of what was kept of the password. If the password changes,
    /// this does not fit any more.
    password: String,
    used: i64,
}

impl Session {
    fn is_of(&self, user: &User) -> bool {
        self.user == user.name && self.password == fingerprint(user.password.text())
    }

    fn is_unused(&self, now: i64) -> bool {
        now.saturating_sub(self.used) > UNUSED
    }
}

impl Sessions {
    /// A line for each session. What cannot be read is left out, so whoever it
    /// was has to sign in again.
    pub fn read(text: &str) -> Sessions {
        let line = |line: &str| {
            let mut cells = line.split('\t').map(String::from);
            let (key, user, password) = (cells.next()?, cells.next()?, cells.next()?);
            Some((key, Session { user, password, used: cells.next()?.parse().ok()? }))
        };
        Sessions { by_key: text.lines().filter_map(line).collect(), has_changed: false }
    }

    /// The file, if it has to be written again.
    pub fn take_changes(&mut self, now: i64) -> Option<String> {
        if !std::mem::take(&mut self.has_changed) {
            return None;
        }
        self.by_key.retain(|_, session| !session.is_unused(now));
        let line = |(key, session): (&String, &Session)| {
            format!("{key}\t{}\t{}\t{}\n", session.user, session.password, session.used)
        };
        Some(self.by_key.iter().map(line).collect())
    }

    /// The file could not be written.
    pub fn keep_changes(&mut self) {
        self.has_changed = true;
    }

    pub fn begin(&mut self, key: String, user: &User, now: i64) {
        if self.by_key.len() >= MOST {
            self.by_key.retain(|_, session| !session.is_unused(now));
            let oldest = self.by_key.iter().min_by_key(|(_, session)| session.used).map(|(key, _)| key.clone());
            if let Some(oldest) = oldest.filter(|_| self.by_key.len() >= MOST) {
                self.by_key.remove(&oldest);
            }
        }
        let password = fingerprint(user.password.text());
        self.by_key.insert(key, Session { user: user.name.clone(), password, used: now });
        self.has_changed = true;
    }

    /// Whose session it is, if it has not ended.
    pub fn use_one<'a>(&mut self, key: &str, users: &'a Users, now: i64) -> Option<&'a User> {
        let session = self.by_key.get_mut(key)?;
        let user = users.find(&session.user).filter(|user| session.is_of(user) && !session.is_unused(now));
        if user.is_some() {
            session.used = now;
        } else {
            // For good: another user of the same name must not get it.
            self.by_key.remove(key);
        }
        self.has_changed = true;
        user
    }

    pub fn end(&mut self, key: &str) {
        self.has_changed |= self.by_key.remove(key).is_some();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use firstbeep_users::{Kept, Role};

    fn users(password: &str) -> Users {
        let mut users = Users::default();
        users.add(User { name: "ann".into(), role: Role::Viewer, password: Kept::of(password).unwrap() }).unwrap();
        users
    }

    #[test]
    fn a_session_ends_when_it_is_not_used() {
        let users = users("correct horse");
        let ann = users.find("ann").unwrap();
        let mut sessions = Sessions::default();
        sessions.begin("a".into(), ann, 0);
        assert!(sessions.use_one("a", &users, UNUSED).is_some());
        assert!(sessions.use_one("a", &users, 2 * UNUSED).is_some(), "it was used in between");
        assert!(sessions.use_one("b", &users, 0).is_none());
        // A restart changes nothing.
        let text = sessions.take_changes(2 * UNUSED).unwrap();
        assert!(sessions.take_changes(2 * UNUSED).is_none());
        let mut sessions = Sessions::read(&format!("{text}nonsense\n"));
        assert!(sessions.use_one("a", &users, 3 * UNUSED).is_some());
        assert!(sessions.use_one("a", &users, 4 * UNUSED + 1).is_none());
        assert!(sessions.use_one("a", &users, 3 * UNUSED).is_none(), "and stays ended");
    }

    #[test]
    fn a_new_password_or_a_new_user_of_the_same_name_ends_it() {
        let before = users("correct horse");
        for after in [users("another horse"), users("correct horse"), Users::default()] {
            let mut sessions = Sessions::default();
            sessions.begin("a".into(), before.find("ann").unwrap(), 0);
            assert!(sessions.use_one("a", &after, 1).is_none());
            assert!(sessions.use_one("a", &before, 1).is_none());
        }
    }

    #[test]
    fn there_are_never_too_many() {
        let users = users("correct horse");
        let ann = users.find("ann").unwrap();
        let mut sessions = Sessions::default();
        (0..MOST + 5).for_each(|i| sessions.begin(i.to_string(), ann, i as i64));
        assert_eq!(sessions.by_key.len(), MOST);
        assert!(sessions.use_one("0", &users, 10).is_none() && sessions.use_one("5", &users, 10).is_some());
    }
}
