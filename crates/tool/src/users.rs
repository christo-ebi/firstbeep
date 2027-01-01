//! `firstbeep user`: who may sign in, and what they may do.
//!
//! It only writes the users file. A server that is running notices that.

use std::io::{IsTerminal, stdin, stdout};
use std::path::{Path, PathBuf};

use firstbeep_link::paths;
use firstbeep_users::{Kept, Role, SHORTEST, User, Users, check_name};

const ROLES: &str = "viewer, operator or admin";

pub fn run(words: &[&str]) -> Result<(), String> {
    let (words, file, role) = read(words)?;
    match (&words[..], role) {
        (["add", name], Some(role)) => add(&file, name, role),
        (["add", _], None) => Err(format!("--role is missing. It is {ROLES}")),
        (["list"], None) => list(&file),
        (["role", name, role], None) => change_role(&file, name, read_role(role)?),
        (["password", name], None) => change_password(&file, name),
        (["remove", name], None) => remove(&file, name),
        _ => Err("Say add, list, role, password or remove. `firstbeep help` shows how".into()),
    }
}

/// The words without the options, the users file, and the role.
fn read<'a>(words: &[&'a str]) -> Result<(Vec<&'a str>, PathBuf, Option<Role>), String> {
    let (mut rest, mut file, mut role) = (vec![], None, None);
    let mut words = words.iter();
    while let Some(word) = words.next() {
        match *word {
            "--users" => file = Some(words.next().ok_or("--users needs a file")?.into()),
            "--role" => role = Some(read_role(words.next().ok_or(format!("--role needs {ROLES}"))?)?),
            option if option.starts_with('-') => return Err(format!("There is no option {option}")),
            word => rest.push(word),
        }
    }
    Ok((rest, file.unwrap_or_else(paths::users), role))
}

fn read_role(name: &str) -> Result<Role, String> {
    Role::read(name).ok_or_else(|| format!("There is no role \"{name}\". It is {ROLES}"))
}

fn add(file: &Path, name: &str, role: Role) -> Result<(), String> {
    check_name(name)?;
    // Said before a password is thought of.
    if Users::load(file)?.is_some_and(|users| users.find(name).is_some()) {
        return Err(format!("There is a user {name} already"));
    }
    let password = ask_password(name)?;
    let users = Users::change(file, |users| users.add(User { name: name.into(), role, password }))?;
    println!("{name} can sign in as {}", role.name());
    if users.iter().count() == 1 {
        println!("From now on everyone has to sign in, on this computer too");
    }
    warn_without_admin(&users);
    Ok(())
}

fn list(file: &Path) -> Result<(), String> {
    let users = Users::load(file)?.unwrap_or_default();
    if users.is_empty() {
        println!("There are no users, so nobody has to sign in");
    }
    users.iter().for_each(|user| println!("{:<9} {}", user.role.name(), user.name));
    Ok(())
}

fn change_role(file: &Path, name: &str, role: Role) -> Result<(), String> {
    let users = Users::change(file, |users| users.find_mut(name).map(|user| user.role = role))?;
    println!("{name} is {} now", role.name());
    warn_without_admin(&users);
    Ok(())
}

fn change_password(file: &Path, name: &str) -> Result<(), String> {
    Users::load(file)?.unwrap_or_default().find_mut(name)?;
    let password = ask_password(name)?;
    Users::change(file, |users| users.find_mut(name).map(|user| user.password = password))?;
    println!("Changed. {name} has to sign in again everywhere");
    Ok(())
}

fn remove(file: &Path, name: &str) -> Result<(), String> {
    let users = Users::change(file, |users| users.remove(name))?;
    println!("Removed {name}");
    if users.is_empty() {
        println!(
            "There are no users left. From now on nobody has to sign in: whoever uses this computer may do \
                  everything"
        );
    } else {
        warn_without_admin(&users);
    }
    Ok(())
}

fn warn_without_admin(users: &Users) {
    if !users.iter().any(|user| user.role.may_manage_recordings()) {
        println!("Nobody is an admin, so nobody can start, stop or delete recordings in the browser");
    }
}

/// Asks twice and shows nothing. Another program can pass it as a line of text.
fn ask_password(name: &str) -> Result<Kept, String> {
    if !stdin().is_terminal() {
        let mut line = String::new();
        stdin().read_line(&mut line).map_err(|e| e.to_string())?;
        return Kept::of(line.trim_end_matches(['\n', '\r']));
    }
    if !stdout().is_terminal() {
        return Err("The password can only be asked for in a terminal".into());
    }
    let ask = |text: String| rpassword::prompt_password(text).map_err(|e| e.to_string());
    let password = ask(format!("Password for {name}, at least {SHORTEST} characters: "))?;
    let kept = Kept::of(&password)?;
    if ask("The same again: ".into())? == password { Ok(kept) } else { Err("The two are not the same".into()) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn options_can_stand_anywhere_and_mistakes_are_named() {
        let (words, file, role) = read(&["add", "--users", "/x/u.kdl", "ann", "--role", "admin"]).unwrap();
        assert_eq!((words, file, role), (vec!["add", "ann"], "/x/u.kdl".into(), Some(Role::Admin)));
        for (words, expected) in [
            (&["add", "ann"][..], "--role is missing"),
            (&["add", "ann", "--role", "boss"], "no role \"boss\""),
            (&["add", "ann", "--role"], "needs viewer"),
            (&["list", "--users"], "needs a file"),
            (&["list", "--fast"], "no option"),
            (&["add", "a b", "--role", "viewer"], "A name has"),
            (&["drop"], "Say add"),
        ] {
            assert!(run(words).unwrap_err().contains(expected), "{words:?}");
        }
    }
}
