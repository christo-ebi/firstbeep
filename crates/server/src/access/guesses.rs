//! Slows down whoever tries passwords.
//!
//! Wrong ones are counted for the name and for the address they came from. After
//! some, both have to wait, longer each time. The wait stays short enough that
//! nobody can lock a person out for good.

use std::collections::HashMap;
use std::net::IpAddr;

use super::SECOND;

/// Wrong passwords before one has to wait: for a name, and for an address, which
/// several people can share.
const FREE_FOR_NAME: u32 = 5;
const FREE_FOR_ADDRESS: u32 = 20;
const FIRST_WAIT: i64 = 15 * SECOND;
const LONGEST_WAIT: i64 = 300 * SECOND;
/// Forgotten after this time without another one.
const FORGET: i64 = 3600 * SECOND;
/// Names and addresses that are counted at once.
const MOST: usize = 2_000;

#[derive(Clone, PartialEq, Eq, Hash)]
enum Who {
    Name(String),
    Address(IpAddr),
}

struct Wrong {
    count: u32,
    last: i64,
}

impl Wrong {
    /// Until when no more are taken.
    fn waits_until(&self, free: u32) -> i64 {
        let Some(beyond) = self.count.checked_sub(free) else { return i64::MIN };
        let wait = FIRST_WAIT.saturating_mul(1 << beyond.min(10)).min(LONGEST_WAIT);
        self.last.saturating_add(wait)
    }
}

#[derive(Default)]
pub struct Guesses(HashMap<Who, Wrong>);

impl Guesses {
    /// Counts an attempt as wrong before it is looked at. An error says how many
    /// seconds to wait, and then the password must not be looked at.
    pub fn begin(&mut self, name: &str, from: IpAddr, now: i64) -> Result<(), i64> {
        let who = both(name, from);
        let ends = who.iter().filter_map(|(who, free)| Some(self.0.get(who)?.waits_until(*free))).max();
        if let Some(left) = ends.map(|end| end.saturating_sub(now)).filter(|left| *left > 0) {
            return Err(left.saturating_add(SECOND - 1) / SECOND);
        }
        for (who, _) in who {
            self.make_room(now);
            let wrong = self.0.entry(who).or_insert(Wrong { count: 0, last: now });
            if now.saturating_sub(wrong.last) > FORGET {
                wrong.count = 0;
            }
            (wrong.count, wrong.last) = (wrong.count.saturating_add(1), now);
        }
        Ok(())
    }

    /// It was right after all. The address only gets back this one, or someone with
    /// a password of their own could go on trying those of others.
    pub fn was_right(&mut self, name: &str, from: IpAddr) {
        let [(name, _), (address, _)] = both(name, from);
        self.0.remove(&name);
        if let Some(wrong) = self.0.get_mut(&address) {
            wrong.count = wrong.count.saturating_sub(1);
        }
    }

    fn make_room(&mut self, now: i64) {
        if self.0.len() < MOST {
            return;
        }
        self.0.retain(|_, wrong| now.saturating_sub(wrong.last) <= FORGET);
        // The fewest wrong ones first, so that many names cannot push out one that waits.
        let least = self.0.iter().min_by_key(|(_, wrong)| (wrong.count, wrong.last)).map(|(who, _)| who.clone());
        if let Some(least) = least.filter(|_| self.0.len() >= MOST) {
            self.0.remove(&least);
        }
    }
}

fn both(name: &str, from: IpAddr) -> [(Who, u32); 2] {
    // Longer ones are nobody's, and must not fill the memory.
    let name = name.chars().take(64).collect();
    [(Who::Name(name), FREE_FOR_NAME), (Who::Address(network(from)), FREE_FOR_ADDRESS)]
}

/// With IPv6, one device has a whole network of addresses.
fn network(address: IpAddr) -> IpAddr {
    match address.to_canonical() {
        IpAddr::V6(address) => IpAddr::V6((u128::from(address) & !u128::from(u64::MAX)).into()),
        address => address,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HERE: IpAddr = IpAddr::V4(std::net::Ipv4Addr::LOCALHOST);

    fn address(number: u32) -> IpAddr {
        IpAddr::V4(number.into())
    }

    #[test]
    fn a_name_has_to_wait_longer_each_time_wherever_it_is_tried() {
        let mut guesses = Guesses::default();
        (0..5).for_each(|i| guesses.begin("ann", address(i), 0).unwrap());
        assert_eq!(guesses.begin("ann", address(9), 0), Err(15));
        assert!(guesses.begin("bob", address(9), 0).is_ok(), "others are not held up");
        assert!(guesses.begin("ann", address(9), FIRST_WAIT).is_ok());
        assert_eq!(guesses.begin("ann", address(9), FIRST_WAIT), Err(30));
        // Never so long that somebody is locked out.
        let mut t = FIRST_WAIT;
        for _ in 0..50 {
            t += LONGEST_WAIT;
            guesses.begin("ann", address(9), t).unwrap();
        }
        assert_eq!(guesses.begin("ann", HERE, t), Err(300));
        assert!(guesses.begin("ann", HERE, t + FORGET + 1).is_ok());
        assert!(guesses.begin("ann", HERE, t + FORGET + 1).is_ok(), "forgotten");
    }

    #[test]
    fn an_address_has_to_wait_whatever_names_it_tries() {
        let mut guesses = Guesses::default();
        for i in 0..20 {
            // A password of its own does not help.
            guesses.begin("mine", HERE, 0).unwrap();
            guesses.was_right("mine", HERE);
            guesses.begin(&format!("user{i}"), HERE, 0).unwrap();
        }
        assert!(guesses.begin("ann", HERE, 0).is_err());
        assert!(guesses.begin("ann", address(1), 0).is_ok());
        let (a, b) = ("2001:db8::1".parse().unwrap(), "2001:db8::ffff:2".parse().unwrap());
        assert_eq!(network(a), network(b));
        assert_eq!(network("::ffff:127.0.0.1".parse().unwrap()), HERE);
    }

    #[test]
    fn the_right_password_forgives_mistakes() {
        let mut guesses = Guesses::default();
        for _ in 0..10 {
            (0..5).for_each(|_| guesses.begin("ann", HERE, 0).unwrap());
            guesses.was_right("ann", HERE);
            guesses.0.remove(&Who::Address(HERE));
        }
    }

    #[test]
    fn many_names_neither_fill_the_memory_nor_free_the_one_that_waits() {
        let mut guesses = Guesses::default();
        (0..5).for_each(|i| guesses.begin("ann", address(i), 0).unwrap());
        (0..2 * MOST as u32).for_each(|i| guesses.begin(&i.to_string(), address(100 + i), 1).unwrap());
        assert!(guesses.0.len() <= MOST);
        assert!(guesses.begin("ann", HERE, 1).is_err());
    }
}
