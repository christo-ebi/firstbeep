//! What the server is told when it starts.

use std::net::SocketAddr;
use std::path::PathBuf;

pub const USAGE: &str = "\
Usage: firstbeep-server --mission <mission.kdl> --web <folder> [options]

  --mission <file>          What the spacecraft consists of
  --web <folder>            The built web page
  --listen <address:port>   Usually 127.0.0.1:8090, for this computer only
  --allow-remote-commands   Lets other devices take control without asking.
                            Plays no part once there are users
  --users <file>            Who may sign in. `firstbeep user` writes it. Without
                            users, nobody has to
  --sessions <folder>       Where recordings are
  --socket <path>           Socket of the recorder";

#[derive(Clone, PartialEq, Debug)]
pub struct Options {
    pub mission: PathBuf,
    pub web: PathBuf,
    pub listen: SocketAddr,
    pub lets_others_command: bool,
    pub users: Option<PathBuf>,
    pub sessions: Option<PathBuf>,
    pub socket: Option<PathBuf>,
}

impl Options {
    pub fn read(words: &[String]) -> Result<Options, String> {
        let (mut mission, mut web, mut users, mut sessions, mut socket) = (None, None, None, None, None);
        let mut listen = SocketAddr::from(([127, 0, 0, 1], 8090));
        let mut lets_others_command = false;
        let mut words = words.iter();
        while let Some(name) = words.next() {
            if name == "--allow-remote-commands" {
                lets_others_command = true;
                continue;
            }
            let value = words.next().ok_or_else(|| format!("{name} needs a value"))?;
            match name.as_str() {
                "--mission" => mission = Some(value.into()),
                "--web" => web = Some(value.into()),
                "--listen" => {
                    listen =
                        value.parse().map_err(|_| format!("\"{value}\" is not an address such as 127.0.0.1:8090"))?;
                }
                "--users" => users = Some(value.into()),
                "--sessions" => sessions = Some(value.into()),
                "--socket" => socket = Some(value.into()),
                _ => return Err(format!("There is no option {name}")),
            }
        }
        Ok(Options {
            mission: mission.ok_or("--mission is missing")?,
            web: web.ok_or("--web is missing")?,
            listen,
            lets_others_command,
            users,
            sessions,
            socket,
        })
    }
}
