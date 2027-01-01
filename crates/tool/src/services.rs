//! `firstbeep up`, `status`, `reload` and `down`: the programs as services of the
//! system, which starts them again if they fail. Needs Linux with systemd.
//!
//! The system also opens the telemetry port and keeps it open while the
//! recorder restarts, so that little is lost.

use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::thread::sleep;
use std::time::{Duration, Instant};

use firstbeep_core::mission::folder::mission_file;
use firstbeep_link::paths;

use crate::check;

const RECORDER: &str = "firstbeep-recorder";
const SERVER: &str = "firstbeep-server";
const SIMULATOR: &str = "firstbeep-sim";
const PROGRAMS: [&str; 3] = [RECORDER, SERVER, SIMULATOR];
const START_WITHIN: Duration = Duration::from_secs(10);

/// What `up` is asked for.
#[derive(PartialEq, Debug)]
struct Wish {
    /// None for the demo.
    mission: Option<PathBuf>,
    listen: SocketAddr,
    lets_others_command: bool,
}

/// How the spacecraft is reached.
struct Link {
    ip: IpAddr,
    tm_port: u16,
    tc_port: u16,
}

pub fn up(words: &[&str]) -> Result<(), String> {
    let wish = read(words)?;
    if PROGRAMS.iter().any(|name| is_running(name)) {
        return Err("FirstBeep is running already. `firstbeep reload` reads the mission file again, \
                    `firstbeep down` stops everything"
            .into());
    }
    let folder = programs()?;
    let is_demo = wish.mission.is_none();
    let mission = wish.mission.unwrap_or_else(|| folder.join("demo/mission.kdl"));
    let mission = mission_file(&mission).canonicalize().map_err(|e| format!("{}: {e}", mission.display()))?;
    let loaded = check::load(&mission)?;
    let link = match &loaded.link {
        Some(link) => Link { ip: link.ip, tm_port: link.tm_port, tc_port: link.tc_port },
        None if is_demo => Link { ip: Ipv4Addr::LOCALHOST.into(), tm_port: 1235, tc_port: 1234 },
        None => return Err(format!("{} has no link, so there is nothing to connect to", mission.display())),
    };
    let result = start_all(&folder, &mission, &link, is_demo, wish.listen, wish.lets_others_command);
    if let Err(problem) = result {
        // Half a ground system would only confuse.
        let _ = down();
        return Err(problem);
    }
    println!("{} is at http://{}", loaded.name, wish.listen);
    Ok(())
}

fn read(words: &[&str]) -> Result<Wish, String> {
    let mut wish =
        Wish { mission: None, listen: SocketAddr::from((Ipv4Addr::LOCALHOST, 8090)), lets_others_command: false };
    let mut words = words.iter();
    while let Some(word) = words.next() {
        match *word {
            "--allow-remote-commands" => wish.lets_others_command = true,
            "--listen" => {
                let address = words.next().ok_or("--listen needs an address such as 127.0.0.1:8090")?;
                wish.listen =
                    address.parse().map_err(|_| format!("\"{address}\" is not an address such as 127.0.0.1:8090"))?;
            }
            option if option.starts_with('-') => return Err(format!("There is no option {option}")),
            path if wish.mission.is_none() => wish.mission = Some(path.into()),
            path => return Err(format!("Only one mission file at a time, so not also {path}")),
        }
    }
    Ok(wish)
}

fn start_all(
    folder: &Path,
    mission: &Path,
    link: &Link,
    is_demo: bool,
    listen: SocketAddr,
    lets_others_command: bool,
) -> Result<(), String> {
    let (tm_port, tc_port) = (link.tm_port.to_string(), link.tc_port.to_string());
    let held = [
        format!("--socket-property=ListenDatagram=0.0.0.0:{tm_port}"),
        "--socket-property=ReceiveBuffer=4M".into(),
        "--socket-property=Timestamping=ns".into(),
    ];
    let recorder = service(RECORDER, folder)
        .args(held)
        .arg(folder.join(RECORDER))
        .args(["--ip", &link.ip.to_string(), "--tm-port", &tm_port, "--tc-port", &tc_port])
        .output();
    succeeded(recorder, RECORDER)?;
    // The system would otherwise wait for the first datagram.
    succeeded(systemctl(&["start", &unit(RECORDER)]).output(), RECORDER)?;

    let mut server = service(SERVER, folder);
    server.arg(folder.join(SERVER)).arg("--mission").arg(mission).arg("--web").arg(folder.join("web"));
    server.args(["--listen", &listen.to_string()]);
    // Named, because a service may look for it elsewhere than `firstbeep user` does.
    server.arg("--users").arg(paths::users());
    if lets_others_command {
        server.arg("--allow-remote-commands");
    }
    succeeded(server.output(), SERVER)?;
    if is_demo {
        let to = format!("127.0.0.1:{tm_port}");
        let simulator = service(SIMULATOR, folder)
            .arg(folder.join(SIMULATOR))
            .args(["--tc-port", &tc_port, "--tm-to", &to, "--problems"])
            .output();
        succeeded(simulator, SIMULATOR)?;
    }
    wait_for(listen)
}

/// The start of a command line that makes a service.
fn service(name: &str, folder: &Path) -> Command {
    let mut command = Command::new("systemd-run");
    command.args(["--user", "--quiet", "--collect", "--expand-environment=no", "--unit", name]);
    // Always again, however often it fails: nobody may be there to help.
    command.args(["-p", "Restart=always", "-p", "RestartSec=50ms", "-p", "StartLimitIntervalSec=0"]);
    command.arg(format!("--working-directory={}", folder.display()));
    command
}

fn wait_for(listen: SocketAddr) -> Result<(), String> {
    let begin = Instant::now();
    while begin.elapsed() < START_WITHIN {
        if TcpStream::connect_timeout(&listen, Duration::from_millis(200)).is_ok() && is_running(RECORDER) {
            return Ok(());
        }
        sleep(Duration::from_millis(50));
    }
    let said = Command::new("journalctl")
        .args(["--user", "--quiet", "--output=cat", "--lines=8", "-u", SERVER, "-u", RECORDER])
        .output()
        .map(|output| String::from_utf8_lossy(&output.stdout).into_owned());
    Err(format!("FirstBeep does not start. It said:\n{}", said.unwrap_or_default()))
}

pub fn status() -> Result<(), String> {
    for name in PROGRAMS {
        let shown = systemctl(&["show", &unit(name), "-p", "NRestarts", "--value"]).output();
        let restarts = shown.map(|output| String::from_utf8_lossy(&output.stdout).trim().to_string());
        match (is_running(name), restarts.unwrap_or_default().as_str()) {
            (false, _) => println!("{name:<18} not running"),
            (true, "0" | "") => println!("{name:<18} running"),
            (true, times) => println!("{name:<18} running, restarted {times} times"),
        }
    }
    Ok(())
}

pub fn reload() -> Result<(), String> {
    if !is_running(SERVER) {
        return Err("FirstBeep is not running".into());
    }
    succeeded(systemctl(&["restart", &unit(SERVER)]).output(), SERVER)
}

pub fn down() -> Result<(), String> {
    // The port first, or the next datagram would start the recorder again.
    let units = [format!("{RECORDER}.socket"), unit(SIMULATOR), unit(SERVER), unit(RECORDER)];
    for name in units {
        // Not every one has to be there.
        let _ = systemctl(&["stop", &name]).output();
    }
    match PROGRAMS.iter().find(|name| is_running(name)) {
        Some(name) => Err(format!("{name} does not stop")),
        None => Ok(()),
    }
}

fn is_running(name: &str) -> bool {
    systemctl(&["is-active", "--quiet", &unit(name)]).status().is_ok_and(|status| status.success())
}

fn unit(name: &str) -> String {
    format!("{name}.service")
}

fn systemctl(words: &[&str]) -> Command {
    let mut command = Command::new("systemctl");
    command.arg("--user").args(words);
    command
}

fn succeeded(result: std::io::Result<std::process::Output>, name: &str) -> Result<(), String> {
    let output = result.map_err(|e| format!("This needs Linux with systemd: {e}"))?;
    if output.status.success() {
        return Ok(());
    }
    Err(format!("{name} cannot be started: {}", String::from_utf8_lossy(&output.stderr).trim()))
}

/// The folder with the programs, the web page and the demo mission.
fn programs() -> Result<PathBuf, String> {
    let own = std::env::current_exe().and_then(|path| path.canonicalize()).map_err(|e| e.to_string())?;
    let folder = own.parent().unwrap_or(Path::new("/")).to_owned();
    match PROGRAMS
        .into_iter()
        .chain(["firstbeep-script", "web/index.html", "demo/mission.kdl"])
        .find(|name| !folder.join(name).exists())
    {
        Some(name) => Err(format!("{} is missing. Run ./install.sh", folder.join(name).display())),
        None => Ok(folder),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wishes_are_read_and_mistakes_named() {
        let wish = read(&["a.kdl", "--listen", "0.0.0.0:80", "--allow-remote-commands"]).unwrap();
        assert_eq!((wish.mission, wish.lets_others_command), (Some("a.kdl".into()), true));
        assert_eq!(wish.listen, "0.0.0.0:80".parse().unwrap());
        let usual = read(&[]).unwrap();
        assert!(usual.listen.ip().is_loopback() && !usual.lets_others_command);
        for (words, expected) in [
            (&["a.kdl", "b.kdl"][..], "one mission"),
            (&["--listen"], "needs an address"),
            (&["--listen", "here"], "not an address"),
            (&["--fast"], "no option"),
        ] {
            assert!(read(words).unwrap_err().contains(expected), "{words:?}");
        }
    }
}
