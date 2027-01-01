//! The users file.
//!
//! ```kdl
//! user "ann" role="operator" password="$argon2id$…"
//! ```
//!
//! Anything odd in it is an error, and then nobody gets in. A mistake must never
//! let someone in who should stay out. For the same reason, an empty file is an
//! error: only a line that says so means that nobody has to sign in.

use std::fs::File;
use std::io::{ErrorKind, Read};
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

use kdl::{KdlDocument, KdlNode};

use crate::{Kept, Role, private};

const HEAD: &str = "// Who may use FirstBeep, and what they may do. Change it with `firstbeep user`.\n";
/// Stands in a file from which the last user was removed.
const NONE: &str = "no-users";
/// Longest name, in characters.
const LONGEST: usize = 40;
/// Larger files are taken for a mistake, in bytes.
const LARGEST: u64 = 1024 * 1024;

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct User {
    pub name: String,
    pub role: Role,
    pub password: Kept,
}

#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Users(Vec<User>);

impl Users {
    /// None if there is no such file.
    pub fn load(path: &Path) -> Result<Option<Users>, String> {
        let explain = |problem: &dyn std::fmt::Display| format!("{}: {problem}", path.display());
        let file = match File::open(path) {
            // A link that leads nowhere is not the same as no file.
            Err(problem) if problem.kind() == ErrorKind::NotFound && path.symlink_metadata().is_err() => {
                return Ok(None);
            }
            file => file.map_err(|e| explain(&e))?,
        };
        let about = file.metadata().map_err(|e| explain(&e))?;
        if about.permissions().mode() & 0o022 != 0 {
            return Err(explain(&"others can write to this file. Run chmod 600 on it"));
        }
        let mut text = String::new();
        file.take(LARGEST).read_to_string(&mut text).map_err(|e| explain(&e))?;
        Users::read(&text).map(Some).map_err(|e| explain(&e))
    }

    fn read(text: &str) -> Result<Users, String> {
        let document = KdlDocument::parse_v2(text).map_err(|_| "this is not a users file, or it is damaged")?;
        let mut users = Users::default();
        let mut says_none = false;
        for node in document.nodes() {
            match node.name().value() {
                NONE if node.entries().is_empty() && node.children().is_none() => says_none = true,
                "user" => {
                    let user = read_user(node)?;
                    if users.has_similar(&user.name) {
                        return Err(format!("{} is in it twice", user.name));
                    }
                    users.0.push(user);
                }
                other => return Err(format!("\"{other}\" means nothing here")),
            }
        }
        if users.0.is_empty() == says_none {
            Ok(users)
        } else {
            Err("it does not say clearly who the users are".into())
        }
    }

    fn to_text(&self) -> String {
        let line = |user: &User| {
            format!("user \"{}\" role=\"{}\" password=\"{}\"\n", user.name, user.role.name(), user.password.text())
        };
        let none = if self.0.is_empty() { format!("{NONE}\n") } else { String::new() };
        format!("{HEAD}{none}{}", self.0.iter().map(line).collect::<String>())
    }

    /// Reads the file, changes it and writes it again, while no other program does.
    pub fn change(path: &Path, change: impl FnOnce(&mut Users) -> Result<(), String>) -> Result<Users, String> {
        let explain = |e: std::io::Error| format!("{}: {e}", path.display());
        if let Some(folder) = path.parent().filter(|folder| !folder.exists()) {
            private::make_folder(folder).map_err(explain)?;
        }
        let folder = match path.parent() {
            Some(folder) if folder != Path::new("") => folder,
            _ => Path::new("."),
        };
        let guard = File::open(folder).map_err(explain)?;
        guard.lock().map_err(explain)?;
        let mut users = Users::load(path)?.unwrap_or_default();
        change(&mut users)?;
        private::write(path, &users.to_text()).map_err(explain)?;
        Ok(users)
    }

    pub fn iter(&self) -> impl Iterator<Item = &User> {
        self.0.iter()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn find(&self, name: &str) -> Option<&User> {
        self.0.iter().find(|user| user.name == name)
    }

    pub fn find_mut(&mut self, name: &str) -> Result<&mut User, String> {
        self.0.iter_mut().find(|user| user.name == name).ok_or_else(|| unknown(name))
    }

    pub fn add(&mut self, user: User) -> Result<(), String> {
        check_name(&user.name)?;
        if self.has_similar(&user.name) {
            return Err(format!("There is a user {} already", user.name));
        }
        self.0.push(user);
        Ok(())
    }

    pub fn remove(&mut self, name: &str) -> Result<(), String> {
        let before = self.0.len();
        self.0.retain(|user| user.name != name);
        if self.0.len() < before { Ok(()) } else { Err(unknown(name)) }
    }

    /// Names that differ only in capitals would be mixed up in a recording.
    fn has_similar(&self, name: &str) -> bool {
        self.0.iter().any(|user| user.name.to_lowercase() == name.to_lowercase())
    }
}

fn unknown(name: &str) -> String {
    format!("There is no user {name}")
}

fn read_user(node: &KdlNode) -> Result<User, String> {
    let name = node.get(0).and_then(|value| value.as_string()).ok_or("a user has no name")?;
    check_name(name)?;
    let property = |key: &str| node.get(key).and_then(|value| value.as_string());
    if node.entries().len() != 3 || node.children().is_some() {
        return Err(format!("{name} needs a role and a password, and nothing else"));
    }
    let role = property("role").and_then(Role::read).ok_or_else(|| format!("the role of {name} is not known"))?;
    let password = property("password").and_then(Kept::read);
    let password = password.ok_or_else(|| format!("the password of {name} is damaged"))?;
    Ok(User { name: name.into(), role, password })
}

/// Names go into recordings and lists, so they are plain. The space stays out
/// because FirstBeep signs with names of its own that have one.
pub fn check_name(name: &str) -> Result<(), String> {
    let is_plain = |c: char| c.is_alphanumeric() || "._-".contains(c);
    let is_good = name.starts_with(char::is_alphanumeric) && name.chars().all(is_plain);
    if is_good && name.chars().count() <= LONGEST {
        return Ok(());
    }
    Err(format!("A name has letters, digits, \".\", \"-\" and \"_\", and at most {LONGEST} of them"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn user(name: &str, role: Role) -> User {
        User { name: name.into(), role, password: Kept::of("correct horse").unwrap() }
    }

    #[test]
    fn users_are_added_changed_and_removed() {
        let folder = std::env::temp_dir().join(format!("firstbeep-users-{}", std::process::id()));
        let path = folder.join("new/users.kdl");
        assert_eq!(Users::load(&path), Ok(None));
        let added = Users::change(&path, |users| {
            users.add(user("ann", Role::Admin))?;
            users.add(user("José", Role::Viewer))
        });
        assert_eq!(Users::load(&path), added.map(Some));
        assert_eq!(path.metadata().unwrap().permissions().mode() & 0o777, 0o600);
        let twice = Users::change(&path, |users| users.add(user("Ann", Role::Viewer)));
        assert!(twice.unwrap_err().contains("already"));
        Users::change(&path, |users| users.find_mut("José").map(|user| user.role = Role::Operator)).unwrap();
        assert_eq!(Users::load(&path).unwrap().unwrap().find("José").unwrap().role, Role::Operator);
        assert!(Users::change(&path, |users| users.remove("bob")).is_err());
        let empty = Users::change(&path, |users| users.remove("ann").and_then(|()| users.remove("José"))).unwrap();
        assert!(empty.is_empty() && Users::load(&path) == Ok(Some(empty)));

        std::fs::set_permissions(&path, PermissionsExt::from_mode(0o666)).unwrap();
        assert!(Users::load(&path).unwrap_err().contains("chmod"));
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn whatever_is_odd_is_an_error() {
        let good = Users(vec![user("ann", Role::Admin)]).to_text();
        assert!(Users::read(&good).is_ok());
        let without = |part: &str| good.replace(part, "");
        for (text, why) in [
            (String::new(), "empty"),
            (HEAD.into(), "only a comment"),
            (good.chars().take(good.len() / 2).collect(), "half of it"),
            (without(" role=\"admin\""), "no role"),
            (without("\"ann\" "), "no name"),
            (good.replace("admin", "Admin"), "unknown role"),
            (good.replace("argon2id", "argon"), "unknown kind of password"),
            (good.replace("user ", "users "), "unknown word"),
            (good.replace("role", "x=1 role"), "unknown property"),
            (good.replace("ann", "a n"), "a space in a name"),
            (format!("{good}{good}"), "twice the same"),
            (format!("{good}{NONE}\n"), "both"),
            ("<html>".into(), "something else"),
        ] {
            assert!(Users::read(&text).is_err(), "{why}: {text}");
        }
    }

    #[test]
    fn names_are_plain() {
        for name in ["ann", "Ann-Marie", "j.doe_2", "Łukasz"] {
            assert!(check_name(name).is_ok(), "{name}");
        }
        for name in ["", "firstbeep test", "a\tb", "a\nb", "\"a", "-a", ".a", "a/b", &"a".repeat(41)] {
            assert!(check_name(name).is_err(), "{name}");
        }
    }
}
