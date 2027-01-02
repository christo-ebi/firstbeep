# Plan

## Who it is for

| Team | What they need first |
|---|---|
| Flight software | Send a command, see each verification step, read raw packets |
| Verification and validation | Repeatable procedures, pass or fail with evidence, links to requirements |
| Subsystem engineers | One subsystem on a desk, charts, limits, no setup |
| Ground station and operations | Whole-spacecraft health, events, a wall display |

## What makes it different

1. **Each subsystem has its own page.** One page answers "how is the power system?":
   live value, trend, limits, commands and packets together.
2. **Commands appear on the charts.** Every command is marked where it was sent,
   so cause and effect are visible without comparing logs.
3. **The command box shows the exact bytes** before they are sent, and guides you
   from an empty box to a valid command.
4. **The bench knows what is real.** Each subsystem is marked as hardware, simulator
   or not connected, so nobody mistakes simulated data for a real result.
5. **Lost packets are always visible** under each chart, because a flat line can
   mean "stable" or "no data".
6. **Nothing to install for viewers.** One program on the bench machine, and a
   browser everywhere else.

## Steps

### Step 1: The screens (done)
Bench, subsystem, telemetry, compare, commands, runsheets, events, packets, traffic, tests and recordings.
Light, dark, phone, tablet and wall. ECSS PUS, cFS and F´ packets.

Measured on 2 January 2027 in the release build, with the processor slowed 6 times to stand in for a
low-end laptop:

| | Target | Result |
|---|---|---|
| Pause while in use | none over 50 ms | none on Bench, also with 60 cards, and none on charts and tables with all options on. **Still up to 75 ms on Packets, 90 ms on Compare with four lines, and 60 ms on Commands** |
| Enter to command sent | under 16 ms | 12 to 15 ms, 19 ms on the Commands page |
| Frames per second | 60 | 57 to 60 |
| App memory | under 250 MB, not growing | 15 MB, nothing more over 400 page changes with everything switched on |
| Download | under 2.9 MB | **4.2 MB**, compressed 1.5 MB. The cards and chart options are 0.6 MB of it |
| Ready to use | | 2.7 to 3.0 s, partly spent on the demo's first hour |

### Step 2: A real link (done)
Recorder, server, `firstbeep` command, mission files in KDL and test scripts in Starlark, over UDP.
Tried with NASA's cFS 7.0.1 and F´ 4.4.2 on a PC, with their native packets and with ECSS PUS apps
inside. The PUS code of these apps is AcubeSAT's, so it is not our own reading of the standard on both
sides.

| | Result |
|---|---|
| 10,000 packets a second for a minute | none of 599,980 lost, 9 MB for the recorder and 14 MB for the server, also with a screen that takes nothing |
| A simulated day in each standard | memory level at 9 MB |
| Values shown against the log of the app | no difference |

### Step 3: Implementation
Each phase ends with something usable on a real bench.

| Phase | Delivers | Finished when |
|---|---|---|
| **A. First contact** (UDP done) | Server, TCP/UDP/serial links, Space Packets, PUS ST[01] [03] [05] [17], project file, simulator as a separate program, UI on live data | A ping and a housekeeping report work against real hardware over serial |
| **B. Bench tool** (recording and F´ dictionary done) | Recording and replay, limits, F´ dictionary import, TM/TC transfer frames, raw byte console | An F´ reference deployment can be commanded and monitored without its own GDS |
| **C. Test runner** (scripts and command line done) | Runsheets and procedures as files run by the server, reports with evidence, Python client for pytest, command-line tool for CI | A procedure runs unattended in CI and produces a report |
| **D. Wider coverage** | XTCE import, CAN link, file transfer (CFDP), COP-1, ST[11] [12] [20], custom dashboards | A YAMCS project's XTCE file loads and decodes the same values |
| **E. Many users** | Sign-in and roles, single commander at a time, audit log, TLS | Two teams share a bench safely |
| **F. Other platforms** | Windows and macOS packages, Android app, ground station links | Same test suite passes on each platform |

Compared with the F´ GDS, phases A to C cover commands, events, channels, charts,
logs and sequences. File uplink and downlink come in phase D.

## Main risks

| Risk | How we handle it |
|---|---|
| Missions tailor PUS differently | Packet layouts come from the mission database. Only the standard headers are in code. |
| High data rates overwhelm the browser | The server thins data to what the screen can show. Raw data stays on the server. |
| A command is sent by mistake | Press-and-hold for critical commands, one commander at a time, full audit log. |
| Wrong decoding goes unnoticed | Golden packets from other tools, round-trip tests and fuzzing for every decoder. |
| The scope grows into full mission control too early | Phases A to C only serve the bench. |

## Decisions for you

1. **Name.** FirstBeep. A web search found no other. Check the trademark databases before publishing.
2. **License.** Decided: GNU AGPL, version 3, so that nobody can make a closed product out of it. Mission files,
   tests and add-ons may stay private, see [LICENSE-EXCEPTION.md](../LICENSE-EXCEPTION.md).
3. **First hardware.** Which link and framing does your FlatSat use (UART, CAN,
   TCP, F´, custom)? This decides the order of work in phase A.
4. **PUS version.** Proposed: PUS-C first, PUS-A later if you need it.
5. **Mission database.** Proposed: our own short text format as the native one,
   importing F´ dictionaries and XTCE.
