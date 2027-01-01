//! Who gets in, without a network.

use super::*;
use firstbeep_users::{Kept, User, Users};

struct Place(PathBuf);

impl Place {
    fn new(name: &str) -> Place {
        let folder = std::env::temp_dir().join(format!("firstbeep-access-{}-{name}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        Place(folder)
    }

    fn users(&self) -> PathBuf {
        self.0.join("users.kdl")
    }

    fn add(&self, name: &str, role: Role) {
        let password = Kept::of("correct horse").unwrap();
        Users::change(&self.users(), |users| users.add(User { name: name.into(), role, password })).unwrap();
    }

    fn open(&self, lets_others_command: bool) -> Arc<Access> {
        Access::open(&self.users(), &self.0.join("token"), 8090, lets_others_command).unwrap()
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn headers(list: &[(&'static str, &str)]) -> HeaderMap {
    list.iter().map(|(name, value)| (name.parse().unwrap(), value.parse().unwrap())).collect()
}

fn here() -> SocketAddr {
    "127.0.0.1:5000".parse().unwrap()
}

fn elsewhere() -> SocketAddr {
    "192.168.1.7:5000".parse().unwrap()
}

#[test]
fn without_users_the_device_decides() {
    let place = Place::new("device");
    let may = |access: &Access, from| {
        let visitor = access.who(from, &HeaderMap::new()).unwrap();
        assert!(visitor.name.is_empty() && visitor.role_name().is_empty() && visitor.may_write_notes());
        (visitor.may_command(), visitor.may_manage_recordings())
    };
    let access = place.open(false);
    assert_eq!((may(&access, here()), may(&access, elsewhere())), ((true, true), (false, false)));
    assert_eq!(may(&place.open(true), elsewhere()), (false, false), "not even then, if nobody can tell who it is");

    // With its cookie, a device can be given control, or take it if everyone may.
    let cookie = headers(&[("cookie", "firstbeep-8090-device=1234")]);
    for lets_others_take in [false, true] {
        let device = place.open(lets_others_take).who(elsewhere(), &cookie).unwrap();
        assert!(device.may_command() && device.key.starts_with("device:") && !device.key.contains("1234"));
        assert_eq!(device.may_take_control(), lets_others_take);
    }
    assert_eq!(access.who(here(), &cookie).unwrap().key, HOME, "this computer is one device, whatever the browser");
}

#[test]
fn with_users_everyone_has_to_sign_in_wherever_they_are() {
    let place = Place::new("everyone");
    let access = place.open(true);
    let before = access.who(here(), &HeaderMap::new()).unwrap();
    place.add("ann", Role::Viewer);
    for from in [here(), elsewhere()] {
        assert_eq!(access.who(from, &HeaderMap::new()), Err(Closed::SignInFirst));
        assert_eq!(access.who(from, &headers(&[("cookie", "firstbeep-8090=wrong")])), Err(Closed::SignInFirst));
    }
    assert_eq!(access.again(&before), Err(Closed::SignInFirst), "also who was there before");

    let address = here().ip();
    let token = access.check_password("ann", "correct horse", address, None).ok().flatten().unwrap();
    let cookie = headers(&[("cookie", &format!("other=1; firstbeep-8090={token}"))]);
    let ann = access.who(elsewhere(), &cookie).unwrap();
    assert_eq!((ann.name.as_str(), ann.role_name(), ann.may_command()), ("ann", "viewer", false));
    assert!(!ann.may_write_notes() && access.again(&ann).as_ref() == Ok(&ann));
    // The cookie of a server on another port is not ours.
    assert!(access.who(here(), &headers(&[("cookie", &format!("firstbeep-1={token}"))])).is_err());
    // Neither the token nor the password is on the disk.
    let kept = std::fs::read_to_string(place.0.join("users.sessions")).unwrap();
    assert!(kept.contains("ann") && !kept.contains(&token));

    Users::change(&place.users(), |users| users.find_mut("ann").map(|ann| ann.role = Role::Admin)).unwrap();
    assert!(access.again(&ann).unwrap().may_manage_recordings());
    Users::change(&place.users(), |users| users.remove("ann")).unwrap();
    assert!(access.again(&ann).is_err(), "the last user is gone, and so is the session");
    assert!(access.who(here(), &HeaderMap::new()).unwrap().may_command());
}

#[test]
fn a_users_file_that_is_damaged_or_gone_lets_nobody_in() {
    let place = Place::new("broken");
    place.add("ann", Role::Admin);
    let access = place.open(true);
    let good = std::fs::read(place.users()).unwrap();
    let token = access.check_password("ann", "correct horse", here().ip(), None).ok().flatten().unwrap();
    let cookie = headers(&[("cookie", &format!("firstbeep-8090={token}"))]);
    assert!(access.who(here(), &cookie).is_ok());
    for damaged in [&good[..good.len() / 2], b""] {
        std::fs::write(place.users(), damaged).unwrap();
        assert!(matches!(access.who(here(), &cookie), Err(Closed::Broken(_))));
        assert!(matches!(place.open(true).who(here(), &HeaderMap::new()), Err(Closed::Broken(_))));
    }
    std::fs::remove_file(place.users()).unwrap();
    assert!(matches!(access.who(here(), &cookie), Err(Closed::Broken(_))));
    // Once it is back, everything goes on.
    write_private(&place.users(), &String::from_utf8(good).unwrap()).unwrap();
    assert!(access.who(here(), &cookie).is_ok());
}

#[test]
fn only_programs_on_this_computer_get_in_with_the_token_for_them() {
    let place = Place::new("program");
    place.add("ann", Role::Viewer);
    let access = place.open(false);
    let token = std::fs::read_to_string(place.0.join("token")).unwrap();
    let bearer = format!("Bearer {}", token.trim());
    let program = access.who(here(), &headers(&[("authorization", &bearer)])).unwrap();
    assert!(program.name == PROGRAM && program.may_command() && access.again(&program).is_ok());
    assert!(access.who(elsewhere(), &headers(&[("authorization", &bearer)])).is_err());
    let passed_on = headers(&[("authorization", &bearer), ("x-forwarded-for", "1.2.3.4")]);
    assert!(access.who(here(), &passed_on).is_err());
    assert!(access.who(here(), &headers(&[("authorization", "Bearer x")])).is_err());
    // Another start, another token.
    assert!(place.open(false).who(here(), &headers(&[("authorization", &bearer)])).is_err());
}
