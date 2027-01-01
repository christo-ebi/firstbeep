//! What the recorder is told when it starts.

use std::net::IpAddr;
use std::path::PathBuf;

pub const USAGE: &str = "\
Usage: firstbeep-recorder --ip <address> --tm-port <port> --tc-port <port> [options]

  --ip <address>      Address of the spacecraft. Telemetry from others is ignored
  --tm-port <port>    UDP port that telemetry arrives at
  --tc-port <port>    UDP port that commands are sent to
  --sessions <folder> Where recordings go. Usually ~/.local/share/firstbeep/sessions
  --socket <path>     Socket for the server
  --new               Start a new session, even if the last one was cut off";

#[derive(Clone, PartialEq, Debug)]
pub struct Options {
    pub ip: IpAddr,
    pub tm_port: u16,
    pub tc_port: u16,
    pub sessions: Option<PathBuf>,
    pub socket: Option<PathBuf>,
    pub starts_new: bool,
}

impl Options {
    pub fn read(words: &[String]) -> Result<Options, String> {
        let (mut ip, mut tm_port, mut tc_port) = (None, None, None);
        let (mut sessions, mut socket, mut starts_new) = (None, None, false);
        let mut words = words.iter();
        while let Some(name) = words.next() {
            if name == "--new" {
                starts_new = true;
                continue;
            }
            let value = words.next().ok_or_else(|| format!("{name} needs a value"))?;
            let port = || value.parse::<u16>().map_err(|_| format!("{name}: \"{value}\" is not a port"));
            match name.as_str() {
                "--ip" => ip = Some(value.parse().map_err(|_| format!("\"{value}\" is not an address"))?),
                "--tm-port" => tm_port = Some(port()?),
                "--tc-port" => tc_port = Some(port()?),
                "--sessions" => sessions = Some(value.into()),
                "--socket" => socket = Some(value.into()),
                _ => return Err(format!("There is no option {name}")),
            }
        }
        Ok(Options {
            ip: ip.ok_or("--ip is missing")?,
            tm_port: tm_port.ok_or("--tm-port is missing")?,
            tc_port: tc_port.ok_or("--tc-port is missing")?,
            sessions,
            socket,
            starts_new,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn options_are_read_and_mistakes_named() {
        let read = |text: &str| Options::read(&text.split(' ').map(String::from).collect::<Vec<_>>());
        let options = read("--ip 192.168.1.10 --tm-port 1235 --tc-port 1234 --new").unwrap();
        assert_eq!((options.tm_port, options.tc_port, options.starts_new), (1235, 1234, true));
        for (text, expected) in [
            ("--ip 1.2.3", "not an address"),
            ("--tm-port 99999", "not a port"),
            ("--ip 1.2.3.4 --tm-port 1", "--tc-port is missing"),
            ("--ip", "needs a value"),
            ("--speed 9", "no option"),
        ] {
            assert!(read(text).unwrap_err().contains(expected), "{text}");
        }
    }
}
