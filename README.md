# FirstBeep

**The open ground segment.** A modern, friendly ground system for testing and operating spacecraft, from a single
subsystem on a desk to a FlatSat, and later to orbit. When something looks odd, its specialised graphs help you find
the root cause: what changed, when it began, which command came just before, and how it differs from the last time.

**Live demo: <https://christo-ebi.github.io/firstbeep/>** It runs in your browser with a small simulated
satellite. Nothing to install.

> [!WARNING]
> **Work in progress.** FirstBeep is young and changes often, also in ways that break mission files or recordings. It
> has not been used with real hardware yet. Try it, and tell us what is missing, but do not rely on it. See
> [Status](#status).

![The Bench page: every value of the spacecraft at a glance, with one alarm](docs/images/bench.png)

In October 1957 a small metal ball went *beep*, and radio amateurs everywhere could listen. The first packet from a
spacecraft is still that moment. FirstBeep is for hearing it, and for everything after.

[Features](#features) · [Quick start](#quick-start) · [Your own spacecraft](#your-own-spacecraft) ·
[Documentation](#documentation) · [Status](#status) · [Licence](#licence)

## Features

| | |
|---|---|
| **Live telemetry** | Every value with its limits, history and charts. Old values never look like live ones |
| **Your own Bench page** | 25 kinds of cards to arrange: trends, limits, modes, health, packets, and hints that something is unusual before a limit is crossed |
| **Commanding** | Type, search or use a form. See the exact bytes before sending, and each stage until completion |
| **Three packet standards** | ECSS PUS, NASA cFS and F´, each with its own way to report commands and events |
| **Automated tests** | Scripts that look like Python, runsheets and procedures, with a report for each requirement |
| **Recording that keeps going** | A small program of its own stores everything, also if the rest fails |
| **Packet inspector** | Every field of every packet. For a damaged one, which bits probably broke |
| **Link budget** | Which message costs how much of the downlink, and what a change would save |
| **Made for teams** | Laptop, phone and wall display at once. One person has control, and hands it over |

<table>
  <tr>
    <td width="33%"><img src="docs/images/chart.png" alt="A chart of the bus current, with the command that made it rise"></td>
    <td width="33%"><img src="docs/images/packets.png" alt="A damaged packet, and the byte that probably broke"></td>
    <td width="33%"><img src="docs/images/tests.png" alt="A test that has passed, step by step"></td>
  </tr>
  <tr>
    <td align="center">Cause and effect on one chart</td>
    <td align="center">What broke in a damaged packet</td>
    <td align="center">A test with its evidence</td>
  </tr>
</table>

![A Bench page with cards of your choice: trends, limits, health, modes, and three runs of the same command on top of each other](docs/images/cards.png)

## Quick start

You need Linux with systemd and [Rust](https://rustup.rs). No administrator rights.

```sh
rustup target add wasm32-unknown-unknown
cargo install --locked trunk wasm-bindgen-cli@0.2.130

./install.sh      # builds everything, and installs it into ~/.local
firstbeep up      # starts a simulated spacecraft, Pip-1
```

Open <http://127.0.0.1:8090>. `firstbeep down` ends it. If `firstbeep` is not found, add `~/.local/bin` to your
`PATH`.

### With real flight software

NASA's cFS and F´ come along as git submodules, and run on your computer. One command downloads and builds what is
missing, and starts everything. Your copy has to be a git clone for that.

```sh
flight-software/demo.sh cfs-pus     # or cfs, fprime, fprime-pus
flight-software/demo.sh stop
```

[flight-software/README.md](flight-software/README.md) says what runs there.

## Your own spacecraft

A spacecraft is described in a text file: subsystems, parameters, limits, commands and the link.

```kdl
mission "FlatSat" standard="pus" {
    about "The flight model of our first satellite, on the table in lab 2"
    link "udp" ip="192.168.1.10" tm-port=1235 tc-port=1234
}
subsystem "EPS" name="Electrical Power" {
    app "PCU" apid=0x101 {
        param "BUS_V" name="Bus voltage" type="f32" unit="V" { warning 24 32; alarm 22 33.6; }
        report 1 name="Housekeeping" period=1 { values "*"; }
        command "PING" does="ping"
    }
}
```

```sh
firstbeep check my-bench       # names every mistake, with its line
firstbeep up my-bench
firstbeep reload               # after changes. Recording goes on
```

For F´, `firstbeep import-fprime` makes this file from the dictionary. Start with
[missions/README.md](missions/README.md) and [docs/MISSION-FILE.md](docs/MISSION-FILE.md).

## How it works

```mermaid
flowchart LR
  F[Spacecraft] <-- UDP --> R[Recorder]
  R --> D[(Recording)]
  R <--> S[Server]
  S <--> A[Laptop]
  S <--> B[Phone]
  S <--> C[Wall display]
```

Three separate programs, written in Rust. The **recorder** is small on purpose and stores every byte before anyone
looks at it. The **server** connects it with the screens, runs tests and watches alerts. The **screens** run in any
modern browser, as WebAssembly. If one of them fails, the others go on.

## Documentation

| For users | |
|---|---|
| [User guide](docs/USER-GUIDE.md) | Commands, runsheets, tests, recordings, traffic, control and users |
| [Mission file](docs/MISSION-FILE.md) | How to describe a spacecraft |
| [Test scripts](docs/TEST-SCRIPTS.md) | How to write automated tests |
| [Interfaces](docs/INTERFACES.md) | What FirstBeep listens on, and the plan for UART and CAN |

| For developers | |
|---|---|
| [Contributing](CONTRIBUTING.md) | House rules, checks, and how to add things |
| [Architecture](docs/ARCHITECTURE.md) | How the parts fit together, and why |
| [Safety](docs/SAFETY.md) | What must not go wrong, and the test that shows it |
| [Public demo](docs/DEMO.md) | The demo in the browser, and its scenarios |
| [Add-ons](docs/ADDONS.md) | The plan for add-ons that can stay private |
| [Plan](docs/PLAN.md) and [ideas](docs/IDEAS.md) | What comes next, and what could |

## Status

**Early, and not yet used with real hardware.** It has been tried with its own simulator, and with NASA's cFS 7.0.1
and F´ 4.4.2 on a PC.

| Works today | Planned |
|---|---|
| One UDP link | Several links at once, UART, CAN |
| ECSS PUS services 1, 3, 5, 8, 11 and 17 | More services, file transfer |
| CCSDS space packets | Transfer frames |
| Linux | Add-ons |

FirstBeep is built with safety in mind, but it is **not certified**, and comes without any warranty. Check it
yourself before you command anything that can break.

## Contributing

Reports of mistakes and ideas are very welcome. Code from outside is not taken yet, until the
[contributor agreement](CONTRIBUTOR-AGREEMENT.md) is ready.

## Licence

FirstBeep is free software under the [GNU AGPL, version 3](LICENSE): use it, change it and pass it on. Whoever passes
on a changed version, or offers it over a network, has to show its source.

**Your mission files, test scripts, recordings and add-ons are yours,** and can stay private. An
[additional permission](LICENSE-EXCEPTION.md) says so. If the AGPL does not fit your company, ask for other terms.

NASA's cFS and F´ (Apache 2.0), AcubeSAT's ecss-services (MIT) and the ETL (MIT) come along as submodules. The fonts
Geist and Geist Mono are under the SIL Open Font License. FirstBeep is not connected with NASA or ESA.
