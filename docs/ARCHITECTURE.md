# Architecture

## What exists today

Three programs, so that a fault in one does not stop the others. The recorder matters most.

```mermaid
flowchart LR
  FSW[Spacecraft<br/>or firstbeep-sim] <-- UDP --> R[recorder]
  R --> DB[(session.db)]
  R <-- Unix socket --> S[server]
  DB -- what was missed --> S
  S <-- WebSocket --> UI1[screen]
  S <-- WebSocket --> UI2[screen]
```

The server passes on numbered records and knows the mission only to build commands. Each screen
reads the records with the same `Ground`, so all show the same. The screens cannot make values up: there is
no simulator in them. The public demo is the same app with a pretend server next to it, see [DEMO.md](DEMO.md).

| Crate | Job |
|---|---|
| `proto` | Takes packets apart and builds them. `PacketStandard` has one implementation per standard |
| `core` | The mission's tables, the command language, queues and runsheets, the traffic counters, and `Ground`, which holds everything received and sent |
| `cards` | What the cards of the Bench page and the panels below charts show: calculations and drawings, without a screen |
| `sim` | A spacecraft that speaks in packets, through the same `DataSource` as a real link will |
| `demo` | The public demo, and nothing else: a pretend server for a browser, and the scenarios |
| `link` | What the programs tell each other, and the session database |
| `recorder` | Owns the UDP link, and stores everything that crosses it |
| `server` | Connects the recorder with the screens, and gives commands their sequence counts |
| `script` | Runs one test script, as a program of its own |
| `tool` | The `firstbeep` command: starts and stops the programs, runs tests, checks, exports and writes reports |
| `users` | The users file, passwords, and what each role may do |
| `ui` | Pages, charts, and the signals that tell them what changed |

**One path for data.** `Ground::poll` takes bytes from the source, reads them with the chosen
standard, and updates history, health, commands and traffic. It counts up a revision for each
topic that changed. The UI wakes only what shows that topic. Even the demo's first hour comes
in this way, as records from a server.

**What standards change.** An app is found from the APID and the message together, because an
APID means something else in each standard:

| | ECSS PUS-C | cFS | F´ |
|---|---|---|---|
| APID means | an app | a message | a type of packet |
| Telemetry headers after the first 6 bytes | 14 B, 7 of them time | 6 B time, 4 B spare | 2 B type, 2 B packet ID, 11 B time |
| Checksum in the packet | CRC-16 | commands only, XOR | none |
| Command result from | ST[01] reports | counters in housekeeping, and events | events of the command dispatcher |

**Command results.** The screens show only the steps a standard can report.

| | How a command is accepted or refused | Steps shown |
|---|---|---|
| ECSS PUS | ST[01] reports that name the command by APID and sequence count | Accepted, Started, Progress, Completed |
| cFS | The app's command counter or error counter goes up in housekeeping. Events are not used to decide | Accepted |
| F´ | `CmdDispatcher` events that name the opcode: OpCodeDispatched, OpCodeCompleted, OpCodeError, InvalidCommand | Dispatched, Completed |

For cFS, the counters are expected as the first two bytes of housekeeping, accepted first, as in
NASA's sample app. For F´, the dispatcher's base ID (`0x0500` here) comes from the dictionary.

**Events.** Each standard says where an event belongs and how serious it is, in
`core/src/mission/standards`.

| | Severity comes from | High | Medium | Low | Info | App comes from |
|---|---|---|---|---|---|---|
| ECSS PUS | TM[5,x] subtype | 4 | 3 | 2 | 1 | the event ID, else the APID |
| cFS | event type in the packet | Critical | Error | | Information, Debug | the app name in the event |
| F´ | the dictionary | FATAL | WARNING_HI | WARNING_LO | all others | the component's ID range |

An event that cannot be placed is still listed, as "Unknown source". An unknown cFS type or an
ID missing from the F´ dictionary is shown as Medium. In every standard the ground's own checks
are called Alarm, Warning and Recovered, are outlined and have their own filters, so that nobody
takes them for events the spacecraft sent. On charts, subsystems' events are
an octagon, triangle, ring or dot, and ground checks a diamond with a core, an open diamond or a
tick. Each kind can be switched on and off by itself. The demo's F´ dictionary is a rule in
`standards/fprime.rs`. `firstbeep import-fprime` makes a mission file from the dictionary of a real
deployment. Limit checks are
made by the ground and are the same in every standard.

**Traffic.** Each message has a fixed ring of 300 seconds and 1,440 minutes, so counting a
packet takes constant time and memory does not grow with time. `traffic/plan.rs` and
`traffic/link.rs` are plain calculations on those numbers.

## The recorder

```mermaid
flowchart LR
  FSW[Spacecraft] -- UDP --> R[receive]
  R -- lock-free queue --> S[store]
  S --> DB[(session.db)]
  S -- Unix socket --> SRV[server]
  SRV -- commands --> S
  S -- stored first, then sent --> FSW
  D[disk] -- every 0.1 s --> DB
```

Each box is a thread. `receive` only takes datagrams from the system. `store` is the only one that
writes, so everyone sees the same order. `disk` waits for the disk, so nobody else has to. If one
fails, the program ends and systemd starts it again, while the port stays open.

Measured on 30 December 2026 on the development laptop:

| | Goal | Result |
|---|---|---|
| Datagram to server, 1,000 a second | under 1 ms, 99 % of the time | 0.20 ms typical, 99 % within 0.43 ms |
| The same, 10,000 a second for 10 minutes | the same, without loss | 0.38 ms typical, 99 % within 0.76 ms, 46 ms at worst, none of 6 million lost |
| Command to the link, with the disk | under 20 ms | 2 ms typical, 27 ms at worst |
| Starting again on a session of 1.2 GB | | 84 ms |

The longest waits come when SQLite's journal is started again. That has to happen while packets
keep coming, or the journal grows without end. `speed.rs` checks that it does not.

**Why a Unix socket and not shared memory.** We measured both. Waking the other program takes most
of the time either way, so shared memory was not faster (0.062 against 0.042 ms). It would only win
if the server looked for data all the time, which takes a whole processor core. The same goes for
`io_uring`: it took twice the processor time of a normal read.

**A session** is one SQLite file with three tables:

| Table | Columns |
|---|---|
| `record` | `id` from 1 up, `t` in nanoseconds since 1970, `kind` (0 telemetry, 1 command, 2 note, 3 test step, 4 run or alert, 5 who sends the next command), `bytes` as they crossed the link |
| `incident` | `t`, `kind` (0 started, 1 stopped, 2 lost by the system, 3 lost by a slow disk, 4 not stored, 5 command not sent), `count` |
| `file` | `name`, `t`, `bytes`: the mission file, and the name of the recording |

Decoded values are not kept, because they can always be
worked out again. `firstbeep export` writes them as tables. A name given by a person is a `file` too.

**Changing sessions.** `recording` closes the present session and opens the next one between two
packets, on the thread that writes, so nothing falls in between. `disk` then brings the old one safely
onto the disk. The recorder says where it writes now, the server lets all screens go, and they join the
new session. A chosen folder is remembered in `recordings-go-to.txt` in the usual folder.

**Managing recordings** goes over HTTP (`server/src/recordings.rs`), because downloads and imports are
files. Only the recorder writes to the present session. Copies and tables are made one at a time.

## The server and the screens

- **Joining.** A screen says which session and record it has. The server first notes the number of
  the last record, then sends the ones in between from the database, then everything as it comes. So
  nothing falls in between.
- **Live first.** If more than 2,000 records are missing, the server sends only the last two minutes. The
  screen shows them at once as a short session, asks for the older records a part at a time, and puts the
  whole session together behind it (`ui/src/link/feed.rs` and `catch_up.rs`). Parts are made as large as the
  connection takes in 0.4 s, so live data never waits long behind them. Older records are compressed to
  less than a third. Live ones are not, and leave at once.
- **Slow connections.** The screen tells the server every second what has arrived. If something is on its
  way for more than 2 s, the server holds the rest back and sends it compressed in one go
  (`server/src/pipe.rs`). After 20 s it leaves out what has waited and goes on with what is live. The
  screen loads the rest later. Without this, half a minute of telemetry could queue up in the network.
- **Breaking connections.** After 5 s of silence, the screen opens another connection next to the old one,
  and uses whichever brings something first. If it fails, it is tried again after 1, 2, 4 and then
  every 8 s.
- **How late it is.** The screen works out the server's clock from questions and answers, never from a
  message that may be late (`ui/src/link/clock.rs`). What is wrong is told apart in `quality.rs`: no
  network, silence, delay, too little bandwidth, or a device that is too slow.
- **Commands.** A screen sends the line that was typed. The server checks it and builds the packet,
  the recorder stores and sends it, and it comes back to every screen as a record.
- **Control.** `server/src/control.rs` knows who has control: one person or device. `access` only says who may
  have it. The server looks at both for every message, tells every screen of a change, and keeps the holder in
  `control-<port>` next to the users file. This computer is one device whatever the browser; others have a
  random token in a cookie, of which only a fingerprint is kept.
- **Users.** `server/src/access` tells who is asking, before anything else is done. The users file and the roles
  are in the crate `users`, because `firstbeep user` writes the file and the server reads it, again whenever it
  changes. A browser has a random token in a cookie, of which the server keeps only a fingerprint, next to the users
  file. `firstbeep test` shows a token that the server writes at each start for programs of the same user, next to the
  recorder's socket. Without users, only the device counts: this computer or another one.
- **The folder of a mission** is described in `missions/README.md`. The server reads `mission.kdl` and never
  writes it. `server/src/mission_folder.rs` writes what screens change: `bench.kdl` and the runsheets. Each
  change says what was in the file before, so that it cannot replace what someone else has just done.
- **Runs** are records too: whenever something about a queue, runsheet or procedure changes, its whole state
  is written as text (`core/src/run/record.rs`). So all screens follow, whoever joins later sees it, and it
  stays with the data. `By` says who sends the next command.
- **Slow screens** hold nobody up. If 2,048 messages wait for one, it is cut off, joins again and
  reads what it missed.
- **Test scripts.** The server starts `firstbeep-script` for each test and treats it like a screen: it
  gets the same records and asks for commands the same way, through a pipe. Each step becomes a record
  of the session, so all screens follow it live and it stays with the data. It is a program of its own
  because a script can do what nobody thought of: when it uses too much memory, the script language
  ends the whole program.
- **Services.** `firstbeep up` asks systemd to run the programs, start them again if they fail, and
  hold the telemetry port meanwhile.

The rest of this page describes the full system we are building towards.

## Overview

One server program owns the links, decoding and recording. Every screen, script
and app is a client of the same API.

```mermaid
flowchart LR
  subgraph Bench
    HW[Hardware<br/>UART, CAN, TCP, UDP]
    SIM[Simulator]
  end
  subgraph Server[Server program, Rust]
    LINK[Links] --> FRAME[Framing] --> PKT[Packets] --> DEC[Decode<br/>limits] --> BUS((Live bus))
    CMD[Commanding<br/>checks, encode, verify] --> FRAME
    MDB[(Mission database)] -.-> DEC & CMD
    PKT --> REC[(Recording)]
    BUS --> REC
    BUS --> API[API]
    API --> CMD
    PROC[Test runner] --> API
  end
  HW <--> LINK
  SIM <--> LINK
  API <--> WEB[Browser UI, WebAssembly]
  API <--> APP[Desktop and Android app]
  API <--> PY[Python and CI]
```

## Rules

1. **Raw first.** Every received byte is recorded before it is decoded, so a wrong
   database can be fixed and the session decoded again.
2. **Dependencies point inwards.** Protocol code knows nothing about the server,
   and the server knows nothing about the UI.
3. **The mission lives in data, not code.** No subsystem, packet or command is compiled in.
4. **One way in.** The UI has no private access. If it can do something, so can a script.
5. **Unknown is a state.** Missing data is shown as stale, never as the last good value
   without a mark.

## Planned crates

| Crate | Job | Notes |
|---|---|---|
| `proto` | Space Packets, TM/TC frames, PUS headers, time codes | `no_std`, reusable in flight software. Builds on `spacepackets` |
| `mdb` | Mission database model, checks, importers | Native text format, F´ JSON, XTCE |
| `link` | `Link` trait and serial, TCP, UDP, CAN, replay | One module per transport |
| `core` | Decode pipeline, limits, command verification, traffic | No I/O, so it can be tested with plain values |
| `store` | Sessions, recording, queries | |
| `api` | Message types shared by server and clients | Compiles to WebAssembly |
| `server` | Wires it together, HTTP and WebSocket | Axum. Contains the built UI |
| `ui` | Today's screens, with a client as their `DataSource` | Leptos |
| `sim` | Simulated FlatSat as its own program | Grows out of today's `sim` crate |
| `cli` | `connect`, `send`, `watch`, `run` | For CI |
| `app` | Desktop and Android shell | Tauri 2, phase F |

## Telemetry path

1. A link delivers bytes with a receive time.
2. Framing finds packets. It is a stack chosen per link: raw Space Packets, or
   TM transfer frames with virtual channels, or F´.
3. The packet is recorded, and its sequence count checked for gaps.
   Packets that fail their checksum are kept and counted as damaged, apart from missing
   ones, and their values are never used. Their header may be damaged too, so the subsystem
   they are counted under is a best guess.
   The good packets on either side of a flaw are kept with it, for comparison. Up to two
   flipped bits within a byte are located from the CRC. That answer is the smallest
   change that fits, so it is shown as likely, not certain.
4. The mission database selects a layout from APID, service and subtype, then
   decodes and calibrates the parameters.
5. Limits are checked. A new state must hold for several samples before it raises an event.
6. Values go on the live bus. Slow clients lose intermediate values, never the
   latest one, and never slow the recording.

## Command path

1. Text, form, script and procedure all become the same command request.
2. The server checks arguments, permission and preconditions, and encodes the packet.
3. The request and exact bytes are recorded **before** transmission.
4. ST[01] reports are matched by APID and sequence count to the four stages:
   accepted, started, progress, completed. No answer in time is its own outcome.
5. A command is never resent automatically.
6. Values are compared with the latest commands to **any** subsystem, because one subsystem often
   affects another. The UI reports timing ("3 s after TC 51") and never claims a cause.
   Commands sent within 10 s of each other are listed together.

Queues, runsheets, procedures and alerts are carried out by `core::run::Runner`. The server has one for
everyone (`server/src/runner.rs`). It takes a seat like a screen and reads the same records, so it judges
what people see. The demo's pretend server uses the same runner.

Press-and-hold in the UI prevents slips. It is not a security control. From phase E the
server also enforces roles and who currently holds command authority.

## Subsystems, apps and APIDs

- A **subsystem** is hardware with one link. An **app** (PUS application process) is software
  with its own APID. A subsystem has one or more apps.
- Packets, commands, parameters and events belong to an app, and through it to a subsystem.
- Sequence counts, and the damaged and missing packet counts, are kept per APID. Loss of
  the link is reported once per subsystem.
- Lists filter by subsystem, then by app where the subsystem has several. Search accepts an APID.

## Time-tagged commands, ST[11]

1. The command is encoded as usual, with its own sequence count and acknowledge flags.
2. That packet goes inside a TC[11,4] with the release time (CDS short, 1958 epoch), sent
   to the APID of the scheduler.
3. Two sets of ST[01] reports follow: the scheduler's now, and the command's at release.
4. A release time that has passed, or is less than 5 s away, is stopped on the ground. A
   time of day that has passed never silently becomes tomorrow.
5. The schedule on screen is the ground's expectation. TC[11,17] asks for the real one.

The mission database must define what the standard leaves open: field sizes in ST[11],
time format and epoch, sub-schedules and groups (not used here), and the time margin.

## Acknowledgement, ST[01]

The four flags in the TC header choose which **success** reports are sent. A command sent
without completion reporting ends as "not confirmed", never as "completed". Failures of
acceptance, start and completion are reported whatever the flags say (ECSS-E-ST-70-41C).
Whether failed progress is reported depends on the mission.

Reports are matched by request ID: the first four bytes of the TC, which hold the packet
type, APID and sequence count.

## Standards

| Area | Support |
|---|---|
| CCSDS Space Packets | Phase A |
| PUS-C (ECSS-E-ST-70-41C, 2016) | ST[01] [03] [05] [17] in phase A, then [08] [12] [20]. ST[11] basic scheduling is in the mockup |
| CCSDS TM and TC transfer frames (132.0-B, 232.0-B) | Phase B |
| COP-1, CFDP (727.0-B) | Phase D |
| XTCE | Import in phase D |

A public review draft of PUS-C Rev.1 removes ST[08], function management. Many
missions use it, so we support it, but only as something the mission database
defines. Check whether Rev.1 has been published before fixing a mission baseline.

**F´:** current versions use CCSDS framing by default and describe commands,
events and channels in a dictionary. Support therefore means an importer plus an
F´ payload decoder, on the same framing code.

## Recording

A session is a folder that can be zipped and attached to a test report:

```
2026-12-30T0912_eps-heater/
  session.toml     who, bench setup, firmware versions, database hash
  raw/*.seg        every packet in both directions, append only
  index.sqlite     commands, events, test results, packet index
  params/*.parquet decoded values, can be rebuilt from raw
  mdb/             the exact database used
```

SQLite and plain files need no installation. A server database can be added behind
the same `store` interface for long missions.

## API

- **WebSocket, binary:** subscribe to parameters, events, commands and packets.
  For a chart the client sends the time range and its width in pixels, and gets the
  lowest and highest value per pixel, so short spikes are never hidden.
- **HTTP and JSON:** everything else, documented with OpenAPI. Used by the Python client.

## User interface

- **Leptos** updates only the parts of the page whose values changed. That suits
  hundreds of live values better than redrawing whole pages.
- **Charts** are drawn on a canvas from Rust. They can move to WebGPU later
  without changing the rest of the UI.
- **Smoothing never hides data.** The smooth line is an average of short intervals. The
  true low and high are shaded behind it, samples past a limit get their own dot, and
  gaps always break the line. Raw mode shows every sample.
- **Cards.** Each kind is one function in `cards/src/kinds`: it takes `Ground` and the settings of the card, and returns a
  `Face`, which is texts and a drawing in percent. One renderer, `ui/src/cards`, shows all of them. So each kind can be
  tested without a browser, and none can look different from the others. A new kind needs a line in
  `core/src/mission/layout/kind.rs`, a function, and its name and explanation in `ui/src/cards/catalog.rs`. The compiler
  complains if one is missing.
- **Cards take turns.** Each is worked out once a second, at its own moment, so that many together never hold up the page.
- **Options are off.** What charts and tables show beyond the usual is behind one button (`charts/extras`,
  `telemetry/options.rs`) and costs nothing until it is switched on.
- **Comparing** never puts two value axes on one plot. Parameters with the same unit share
  a scale; otherwise each line uses its own range and the page says so.
- **All live data goes through `Ctx`,** which reads `Ground`. Going live means giving `Ground`
  another `DataSource`. Pages and charts stay as they are.
- **Layout** adapts to the space available. Interface scale and text size are
  separate settings, and the layout is chosen from the space left after scaling.
- **Accessibility:** states have an icon and a word as well as a colour, charts have a
  table view and arrow-key reading, and reduced motion is respected.
- **Problem screens** (loading, failed to load, crashed) are plain HTML outside the
  WebAssembly app, so they still work when the app does not.
- **Offline:** fonts and assets are bundled. A bench has no internet.

## Design targets

To be measured in phase A. These are goals, not results.

| Measure | Target |
|---|---|
| Packet received to value on screen, local network | under 100 ms |
| Sustained packets on a laptop | 10,000 per second |
| Live chart | 60 frames per second |
| Server start | under 1 second |

## Choices and alternatives

| Choice | Alternatives considered | Why |
|---|---|---|
| Leptos 0.8 | Dioxus, egui | Fine-grained updates and normal HTML, so text is sharp and accessible. egui draws its own text and controls. Dioxus is a good second choice. |
| Server plus browser | Desktop app only | Phones, TVs and several teams can look at one bench |
| `spacepackets` | Writing our own | Covers Space Packets, PUS and CFDP, runs in WebAssembly (used in the mockup) |
| Tauri 2 | Electron | Small, Rust, supports Android |
| Traits and compile-time features | Runtime plugins | Simpler and safer to start. WebAssembly plugins can follow once the interfaces settle. |
