//! Turns passwords into what may be kept, and checks them. Argon2id, with the
//! settings that its authors recommend.

use argon2::Argon2;
use argon2::password_hash::phc::PasswordHash;
use argon2::password_hash::{PasswordHasher, PasswordVerifier};

/// Shortest password, in characters.
pub const SHORTEST: usize = 10;
/// Longer ones are taken for a mistake, in bytes.
const LONGEST: usize = 1_000;

/// Of nobody. Checking a password against it takes as long as against a real one.
const NOBODY: &str = "$argon2id$v=19$m=19456,t=2,p=1$c2F0bGluay1ub2JvZHk$AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA";

/// What is kept of a password. The password cannot be worked out from it.
#[derive(Clone, PartialEq, Eq)]
pub struct Kept(String);

impl std::fmt::Debug for Kept {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str("Kept(..)")
    }
}

impl Kept {
    pub fn of(password: &str) -> Result<Kept, String> {
        if password.chars().count() < SHORTEST {
            return Err(format!("The password needs at least {SHORTEST} characters"));
        }
        if password.len() > LONGEST {
            return Err("The password is too long".into());
        }
        let hash: Result<PasswordHash, _> = Argon2::default().hash_password(password.as_bytes());
        hash.map(|hash| Kept(hash.to_string())).map_err(|e| format!("The password cannot be kept: {e}"))
    }

    /// Reads what [`Kept::text`] gave.
    pub fn read(text: &str) -> Option<Kept> {
        let hash = PasswordHash::new(text).ok()?;
        let is_whole = hash.algorithm.as_str() == "argon2id" && hash.salt.is_some() && hash.hash.is_some();
        is_whole.then(|| Kept(text.into()))
    }

    pub fn text(&self) -> &str {
        &self.0
    }

    /// Takes a good part of a second, so do not call it where others wait.
    pub fn is_of(&self, password: &str) -> bool {
        is_of(&self.0, password)
    }
}

/// Takes as long as checking a password, so that nobody can tell from the time
/// whether a name exists.
pub fn waste_time(password: &str) {
    std::hint::black_box(is_of(NOBODY, password));
}

fn is_of(kept: &str, password: &str) -> bool {
    let Ok(hash) = PasswordHash::new(kept) else { return false };
    password.len() <= LONGEST && Argon2::default().verify_password(password.as_bytes(), &hash).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_password_is_known_again_but_not_kept() {
        let kept = Kept::of("correct horse").unwrap();
        assert!(kept.is_of("correct horse") && !kept.is_of("correct horsf") && !kept.is_of(""));
        assert!(!kept.text().contains("correct") && !format!("{kept:?}").contains("argon"));
        assert_ne!(kept, Kept::of("correct horse").unwrap(), "each has a salt of its own");
        assert_eq!(Kept::read(kept.text()), Some(kept));
    }

    #[test]
    fn bad_ones_are_refused() {
        assert!(Kept::of("123456789").is_err() && Kept::of("ÄÖÜäöüßéèê").is_ok());
        assert!(Kept::of(&"x".repeat(LONGEST + 1)).is_err());
        let half = Kept::of("correct horse").unwrap().text().rsplit_once('$').unwrap().0.to_string();
        for text in ["", "correct horse", "$argon2id$v=19$m=19456,t=2,p=1", &half] {
            assert!(Kept::read(text).is_none(), "{text}");
        }
    }

    #[test]
    fn an_unknown_name_takes_as_long_as_a_wrong_password() {
        // The time depends on these settings and on nothing else.
        let settings = |text: &str| text.split('$').take(4).collect::<Vec<_>>().join("$");
        assert_eq!(settings(NOBODY), settings(Kept::of("correct horse").unwrap().text()));
        assert!(Kept::read(NOBODY).is_some());
    }
}
