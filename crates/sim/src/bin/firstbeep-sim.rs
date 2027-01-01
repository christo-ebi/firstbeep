//! `firstbeep-sim`: the simulated spacecraft as a program of its own. It talks
//! over UDP like a real one, so the whole ground system can be tried with it.

use std::net::{SocketAddr, UdpSocket};
use std::process::ExitCode;
use std::thread::sleep;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use firstbeep_core::mission::use_standard;
use firstbeep_core::proto::{Standard, packet};
use firstbeep_core::source::DataSource;
use firstbeep_sim::{PROBLEMS, Simulator};

const USAGE: &str = "\
Usage: firstbeep-sim --tc-port <port> --tm-to <address:port> [options]

  --tc-port <port>       UDP port that commands arrive at
  --tm-to <address:port> Where telemetry goes
  --standard <name>      pus, cfs or fprime. Usually pus
  --problems             Plays a problem every two minutes";

/// How often commands are looked for.
const LOOK_EVERY: Duration = Duration::from_millis(20);
const PROBLEM_EVERY: f64 = 120.0;

struct Options {
    tc_port: u16,
    tm_to: SocketAddr,
    standard: Standard,
    plays_problems: bool,
}

fn main() -> ExitCode {
    let words: Vec<String> = std::env::args().skip(1).collect();
    let result = read(&words).map_err(|problem| format!("{problem}\n\n{USAGE}")).and_then(|options| {
        use_standard(options.standard);
        run(&options).map_err(|problem| problem.to_string())
    });
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(problem) => {
            eprintln!("{problem}");
            ExitCode::FAILURE
        }
    }
}

fn read(words: &[String]) -> Result<Options, String> {
    let (mut tc_port, mut tm_to, mut standard, mut plays_problems) = (None, None, Standard::Pus, false);
    let mut words = words.iter();
    while let Some(name) = words.next() {
        if name == "--problems" {
            plays_problems = true;
            continue;
        }
        let value = words.next().ok_or_else(|| format!("{name} needs a value"))?;
        let wrong = || format!("{name}: \"{value}\" makes no sense");
        match name.as_str() {
            "--tc-port" => tc_port = Some(value.parse().map_err(|_| wrong())?),
            "--tm-to" => tm_to = Some(value.parse().map_err(|_| wrong())?),
            "--standard" => standard = Standard::from_key(value).ok_or_else(wrong)?,
            _ => return Err(format!("There is no option {name}")),
        }
    }
    Ok(Options {
        tc_port: tc_port.ok_or("--tc-port is missing")?,
        tm_to: tm_to.ok_or("--tm-to is missing")?,
        standard,
        plays_problems,
    })
}

fn run(options: &Options) -> std::io::Result<()> {
    let link = UdpSocket::bind(("0.0.0.0", options.tc_port))?;
    link.set_nonblocking(true)?;
    let mut spacecraft = Simulator::new(now().floor());
    println!(
        "Simulating in {}: commands at UDP port {}, telemetry to {}",
        options.standard.label(),
        link.local_addr()?.port(),
        options.tm_to
    );
    let mut buffer = vec![0; 65_535];
    let mut next_problem = now() + PROBLEM_EVERY;
    let mut problems = PROBLEMS.iter().cycle();
    loop {
        while let Ok((length, _)) = link.recv_from(&mut buffer) {
            packet::split(buffer.get(..length).unwrap_or_default()).for_each(|packet| spacecraft.send(packet, now()));
        }
        for packet in spacecraft.receive(now()) {
            // Nobody has to listen. A spacecraft does not mind either.
            let _ = link.send_to(&packet.bytes, options.tm_to);
        }
        if options.plays_problems && now() > next_problem {
            problems.next().into_iter().for_each(|problem| spacecraft.play(problem.effect(), now()));
            next_problem += PROBLEM_EVERY;
        }
        sleep(LOOK_EVERY);
    }
}

fn now() -> f64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs_f64()
}
