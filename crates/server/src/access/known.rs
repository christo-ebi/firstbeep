//! The users, read again whenever their file changes.

use std::os::unix::fs::MetadataExt;
use std::path::PathBuf;

use firstbeep_users::Users;

pub struct Known {
    path: PathBuf,
    /// None if there is no users file. An error keeps everyone out.
    state: Result<Option<Users>, String>,
    stamp: Stamp,
}

/// Differs if the file does: when it was written, its size and its place on the
/// disk. None if there is no file.
type Stamp = Option<(i64, i64, u64, u64, u32)>;

impl Known {
    pub fn load(path: PathBuf) -> Known {
        // Looked at first. If it changes meanwhile, it is read once more.
        let stamp = stamp(&path);
        Known { state: Users::load(&path), path, stamp }
    }

    /// None if nobody has to sign in.
    pub fn users(&mut self) -> Result<Option<&Users>, String> {
        let stamp = stamp(&self.path);
        if stamp != self.stamp {
            self.stamp = stamp;
            let new = match Users::load(&self.path) {
                // Maybe a disk is gone, or someone is just replacing it. This must
                // not open the door.
                Ok(None) => Err(format!(
                    "{} is gone. If nobody should have to sign in any more, restart the server",
                    self.path.display()
                )),
                other => other,
            };
            if new != self.state {
                self.state = new;
                println!("{}", self.describe());
            }
        }
        match &self.state {
            Ok(users) => Ok(users.as_ref().filter(|users| !users.is_empty())),
            Err(problem) => Err(problem.clone()),
        }
    }

    /// How things are, for the log.
    pub fn describe(&self) -> String {
        match &self.state {
            Ok(Some(users)) if !users.is_empty() => {
                format!("Everyone has to sign in. {} users in {}", users.iter().count(), self.path.display())
            }
            Ok(_) => format!("Nobody has to sign in. There are no users in {}", self.path.display()),
            Err(problem) => format!("NOBODY CAN SIGN IN. {problem}"),
        }
    }
}

fn stamp(path: &PathBuf) -> Stamp {
    let about = std::fs::metadata(path).ok()?;
    Some((about.mtime(), about.mtime_nsec(), about.size(), about.ino(), about.mode()))
}
