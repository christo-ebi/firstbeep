# User guide

How to work with FirstBeep, from the first command to a test report. To install it, see the
[README](../README.md).

- [A first tour](#a-first-tour)
- [The command box](#the-command-box)
- [Runsheets](#runsheets)
- [Test scripts](#test-scripts)
- [Recordings](#recordings)
- [Traffic](#traffic)
- [Control](#control): who may command
- [Users](#users): signing in
- [Packet standards](#packet-standards)

## A first tour

With the demo spacecraft Pip-1, from `firstbeep up` or the public demo:

1. Open **EPS**. The chart shows a heater test from earlier in the simulated
   hour, with each command marked where it was sent.
2. Press `/`, pick `EPS.SET_HEATER`, choose `ON`, and press Enter. Watch the
   four verification dots fill in, then the temperature climb.
3. Try `EPS.SET_PAYLOAD_RAIL state=ON`. It is critical, so you must hold the button.
4. Set the computer to SAFE, then command the wheel. The subsystem refuses.
5. Open **Tests** and run "Battery heater switching", then "Camera aliveness",
   which fails because the camera is not connected.
6. Drag across any chart to zoom in, then double-click to reset. Open **Compare**
   and try "Every temperature", then switch between Stacked and Overlaid.
7. Open **Commands** to see the PUS service 1 status reports for each command.
8. Click the time of any event to see that moment on a chart, then press Compare to
   add more graphs for the same moment. Packet times work too. **Go to time** on any
   chart jumps to a time you type, such as `05:19:29` or `10m ago`.
9. In **Settings**, change the interface scale and text size.
10. Click a **damaged** (purple, above the line) or **missing** (red, below it) mark
    under a chart. A damaged packet opens with the bits that probably broke, its header
    checks and its values next to the last good ones. A missing one shows its neighbours.
11. Open **Packets**, pick a packet, and point at a field to see its bytes.

## Your own Bench page

The Bench page consists of cards. **Customize** lets you add, move, resize and remove them:

1. Press **Add a card**, choose a kind, and what it is about. The preview shows the real thing.
2. Drag a card to move it, with a finger by the dots in its corner. Or use its arrows. **S**, **M** and **L** make it one, two or three columns wide.
3. Press **Save**. The page is then the same on every screen.

The **?** on each card says how to read it.

| For | Cards |
|---|---|
| A quick look | Coloured tiles, Health history |
| Single values | Value, Limits, Watch list, Biggest changes |
| Charts | Trend, Compare, Ranges, Distribution, One against another, Many values at once, Orbit on orbit |
| States and packets | Modes and switches, On time, Packets, Packet rhythm |
| Commands and tests | Commands, After a command, Same command again, Time to answer, Tests |
| What limits miss | Usual range, Slow drift, Outlook |

**The last three are hints, never alarms.** They learn from what was there before, so a fault that was there from
the beginning looks usual. A new level that stays is not learned, however long it lasts. All cards look back at most 4 hours.

**Arrange tiles**, on the card with the coloured tiles, chooses which parameters have a tile. Drag the dots to move
a tile within its subsystem, or the whole subsystem. Hidden ones are still received, checked and
recorded, and appear by themselves while they are out of limits. Without the card with the tiles, **Out of limits**
beside the cards still lists them.

Where several values come in a second, charts show their average and the true lowest and highest. Change is always the
present value less the first one in view.

## More on a chart

The button **···** above a chart switches on what it does not show by itself. What you choose stays so in this browser.

| | |
|---|---|
| **Fit the line** | Uses the whole height for the line, so small changes can be seen. Limits can be out of sight |
| **Low and high** | Marks the lowest and the highest value in view |
| **Modes and switches** | Strips below the chart, on the same time axis. **Choose** adds those of other subsystems |
| **Overview** | All there is on record. Click or drag to go to another time |
| **Earlier time** | The same value from 5 minutes to 2 hours before, in grey |
| **Measure** | Drag from A to B: time, change, change per minute, low, average, high. With the keyboard: arrows and Enter |
| **Try a limit** | How often another limit would have warned. It changes nothing |
| **Frequency** | Whether the value swings in a rhythm. Telemetry once a second only shows rhythms slower than 2 seconds |

On the **Telemetry** page, **Options** sets the time of the small curves, puts what is nearest to its limit first, and
adds a column with the change, the range on the limit bars, and a chart for the row you point at.

## The command box

It is at the foot of every page. The button in its corner keeps it open, or lets it
shrink to a small button whenever you click beside it or move the mouse away. `/` opens it again.

| Type | What happens |
|---|---|
| `battery temp` | Finds the parameter, shows its live value, opens its chart |
| `EPS.SET_HEATER state=ON` | Sends a command |
| `EPS.SET_HEATER state=ON expect BAT_TEMP > 25 in 60s` | Sends it, then passes or fails on the value |
| `OBC.PING; wait 10s; THM.PING` | Runs a queue. Stops at the first step that fails |
| `note swapped harness` | Marks the charts and the test record |
| `alert BUS_V < 27` | Alerts everyone each time this becomes true, also while no page is open. Again only after five good seconds, so that noise alerts once |
| `raw 19 01 C0 33 …` | Decodes a packet, and can send it exactly as typed |

In ECSS PUS, every command also takes two options:

| Option | Meaning |
|---|---|
| `at=+10m`, `at=12:30:00`, `at=2026-12-31T12:30:00` | Time-tagged. Sent now inside a TC[11,4], kept in the on-board schedule, and run at that time (UTC) |
| `ack=none`, `ack=accept,complete` | Which success reports to ask for. All four by default |

A subsystem can have several apps, each with its own APID. `EPS.SET_HEATER` is enough
where the name is clear. Where two apps offer the same command, the short name means the
main app, and the others are written `OBC.DATA.PING`.

The up arrow recalls earlier entries, and the star keeps a favourite.

## Runsheets

A runsheet is a saved list of lines that run in order. Each line uses the same
language as the command box, plus:

| Line | What it does |
|---|---|
| `expect BUS_V > 27 in 10s` | Passes or fails on a value |
| `wait 10s` | Pauses |
| `hold Check the harness` | Waits for a person to continue |
| `note Vacuum reached` | Marks the charts |
| `watch OBC.MODE` | Shows the live value in place and records it |
| `# text` | Comment |

Tick lines to run only those, or press the play button on one line. **Add telemetry**
pins live tiles that show what changed after each command.

Runsheets and queues go on when you close the page. Every screen shows them, and anyone
who may command can continue or stop them.

Each runsheet is a text file in the folder `runsheets` of the mission, shared by all
screens. If two people change the same one, both versions are kept. The files can go into git next to the
flight software, and can be edited by hand. A run stops at the first failure and offers retry, skip or stop.

## Test scripts

Tests are small scripts next to the mission file. Run them on the **Tests** page or with
`firstbeep test`. The steps and the result stay with the recording.

```python
def test_heater_draws_current():
    "EPS-REQ-0121: the heater draws current"
    before = tm("EPS.BUS_I")
    send("EPS.SET_HEATER", state="ON")
    expect("EPS.BUS_I", above=before + 0.2, within=20)
```

[docs/TEST-SCRIPTS.md](TEST-SCRIPTS.md) explains all functions.

**Report** on the Tests page opens a page to print or to mail, with every step, the commands, the
requirements, and what weakens the evidence. The menu of a recording has one about everything in it.

## Recordings

Everything that crosses the link is kept in `~/.local/share/firstbeep/sessions`, one file a session.
The **Recordings** page shows the present one, with its size, what was lost, and how long the disk will last.

| To | Do this |
|---|---|
| Begin a new file, for example for each test | **New recording**. Nothing is lost in between |
| Record nothing for a while | **Stop**. Telemetry and commands go on, and every screen says that nothing is kept |
| Keep recordings elsewhere | **Change folder**. If that folder is gone at the next start, the usual one is used, and the page says so |
| Look at an earlier one | **Open** |
| Pass one on, or use it in a spreadsheet | The menu with three dots: the whole recording, a test report, or CSV tables |
| Look at one from another computer | **Import**. It is checked first |
| Name or delete one | The same menu. Deleting needs a press and hold |

Other devices can look and download, but change nothing unless they may command. The folder can only be
changed on the computer that records. Without the screens:

```sh
firstbeep check-recording <session.db>     # what is missing or damaged
firstbeep export <session.db> <folder>     # values, events, commands and tests as CSV
firstbeep report <session.db> report.html  # what the tests showed, to print or to mail
```

## Traffic

**Traffic** shows what each message costs on the ground link. Drag the chart, or use its buttons, to go back in
time: an hour by the second, and a day by the minute, as far as this page has loaded it.

- **Measured:** rate, share, packets per second, size, and overhead of every message, added up
  by subsystem, app or message. Open a message to see where its bytes go, and what the same
  data would cost in the other standards.
- **Worth a look:** messages that are mostly overhead, repeat themselves, come faster than
  planned or never came.
- **Snapshots** compare two situations, such as SAFE and NOMINAL. **CSV** exports the table.
- **Plan:** choose Downlink, Store or Off and a period for each message, and see the new load
  at once. The plan is only a calculation. Nothing is sent to the spacecraft.
- **Radio link** (optional): frame length, error correction, rate and passes, with presets.

Only packets that cross the ground link are counted, not traffic between subsystems on board.

## Control

**One device has control, all others see everything live and cannot command.** At first it is the computer that
runs FirstBeep. The button at the top right says who has it.

| To | Do this |
|---|---|
| Get control | Press the button, then **Ask for control**. Whoever has it sees the question on every page |
| Hand it over | Press **Hand over** when someone asks, or choose someone in the menu of the button |
| Take it back | **Take control** on the computer that runs FirstBeep. It never has to ask |

- Control stays where it is when a connection breaks or the server restarts. So hand it to your phone before
  you leave the computer.
- What is running goes on when control moves. Whoever has control can stop it.
- The recording says when control moved, and who sent each command. Names are typed in, not proven. If you need
  proof, use sign-in.
- `--allow-remote-commands` lets every device take control without asking, for a computer where nobody sits.

## Users

Sign-in is optional, for larger teams or to prove who did what. At first nobody has to. As soon as there is one user, **everyone
has to sign in, on every device and also on this computer**, and their role decides what they may do.
`--allow-remote-commands` then plays no part.

One at a time has control here too, on all devices where they have signed in. If nobody has it, whoever commands
first gets it. An admin can take it without asking.

```sh
firstbeep user add ann --role admin      # asks for a password of at least 10 characters
firstbeep user add ben --role operator
firstbeep user list
firstbeep user role ben viewer
firstbeep user password ben
firstbeep user remove ben
```

| Role | May |
|---|---|
| `viewer` | Look at everything, and download recordings |
| `operator` | Also send commands, run queues, runsheets and tests, write notes, and change alerts, runsheets and the Bench page |
| `admin` | Also start, stop, name, import and delete recordings. Their folder only on the computer that records |

Changes count at once, without a restart. Whoever is removed or gets another password is signed out. A session
ends after 12 hours in which no page was open, or with **Sign out** in the menu of the connection at the top right.
Recordings say who sent each command, and who wrote each note.

- `firstbeep test` runs only while nobody has control, and needs no password for the person who runs the server, on the same computer.
- Users are in `~/.config/firstbeep/users.kdl`. If that file is damaged or disappears, nobody gets in until it is
  repaired. `journalctl --user -u firstbeep-server` says what is wrong.
- Passwords cross the network as they are typed. For other devices, put something with https in front, such as
  `tailscale serve 8090`, and let the server listen on this computer only.

## Packet standards

The mission file names the standard. In the public demo, it can be changed behind "Simulated data".

| | ECSS PUS | NASA cFS | F´ |
|---|---|---|---|
| Damaged telemetry can be seen | yes | no | no |
| Command result | accepted, started, progress, completed | accepted or refused, from counters | dispatched, completed or failed, from events |
| Time-tagged commands, choice of reports | yes | no | no |

Runsheets, favourites and alerts are kept apart for each standard.
