//! What each role allows. Whoever wants to know asks one of the questions here,
//! and never compares roles.

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Role {
    /// Looks at everything and downloads recordings.
    Viewer,
    /// Also works with the spacecraft.
    Operator,
    /// Also manages the recordings.
    Admin,
}

impl Role {
    pub const ALL: [Role; 3] = [Role::Viewer, Role::Operator, Role::Admin];

    pub fn name(self) -> &'static str {
        match self {
            Role::Viewer => "viewer",
            Role::Operator => "operator",
            Role::Admin => "admin",
        }
    }

    pub fn read(name: &str) -> Option<Role> {
        Role::ALL.into_iter().find(|role| role.name() == name)
    }

    /// Commands, and what leads to commands: queues, runsheets and tests. Also
    /// notes, alerts, the runsheet files and what the Bench page shows.
    pub fn may_command(self) -> bool {
        match self {
            Role::Viewer => false,
            Role::Operator | Role::Admin => true,
        }
    }

    /// Start, stop, name, import and delete them, and change their folder.
    /// Everyone may look at them and download them.
    pub fn may_manage_recordings(self) -> bool {
        match self {
            Role::Viewer | Role::Operator => false,
            Role::Admin => true,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_role_may_do_more_than_the_one_before() {
        let may = |role: Role| (role.may_command(), role.may_manage_recordings());
        assert_eq!(Role::ALL.map(may), [(false, false), (true, false), (true, true)]);
        assert!(Role::ALL.iter().all(|role| Role::read(role.name()) == Some(*role)));
        assert!(Role::read("Admin").is_none() && Role::read("").is_none());
    }
}
