# Add-ons

**A plan. Nothing of this is built yet.** What is mission or company specific should neither have to be public nor be
mixed into FirstBeep. An add-on is a program of its own that FirstBeep talks to. It can be written in any language,
live in a private repository, and have any licence ([LICENSE-EXCEPTION.md](../LICENSE-EXCEPTION.md)).

## What an add-on can do

| | Example |
|---|---|
| **Listen** | Gets values, events, commands and raw packets, live and from recordings |
| **Report back** | Sends values and events of its own, which then have charts, limits and alerts like all others |
| **Show a page** | Has an entry in the sidebar, with its own tables and drawings |
| **Read a packet format** | Turns a company's own packets into values that FirstBeep knows, and commands into packets |

## How it looks

A folder next to the mission file, as tests have one:

```text
my-bench/
  mission.kdl
  addons/
    bus-analysis/
      addon.kdl
      run.py
      page/index.html
```

```kdl
addon "Bus analysis" {
    run "python3" "run.py"
    page "page"                 // shown in the sidebar
    reads "packets" "values"    // nothing else is sent to it
    may command=#false          // the usual
}
```

The server starts it, as it starts test scripts today. They talk in lines of JSON over its input and output, so a
first add-on takes ten lines:

```python
import json, sys
for line in sys.stdin:
    message = json.loads(line)
    if message["kind"] == "value" and message["name"] == "EPS.BUS_I":
        power = message["value"] * 28
        print(json.dumps({"kind": "value", "name": "POWER", "value": power, "unit": "W"}), flush=True)
```

## What it must never do

| Hazard | Safeguard |
|---|---|
| A slow or broken add-on holds up recording or commanding | It is a program of its own and sits behind the server. The recorder does not know of it. What it does not take in time is left out, and it is told so |
| It crashes again and again | It is started again a few times, then stays off, and its page says why |
| Its values are taken for telemetry | They carry its name everywhere, and are recorded apart from what the spacecraft sent |
| It commands the spacecraft unnoticed | Only if the mission says `may command=#true` **and** whoever has control has switched it on. Its name is recorded with each command |
| Its page reaches into FirstBeep | It is shown in a frame without access to the rest of the page. It gets data only through its program |
| An update of FirstBeep breaks it | The interface has a version. Messages are only added to, and an add-on that needs another version is told so at the start |

## First example: who talks to whom inside the satellite

Shows the traffic between subsystems: which subsystem sends what to which other one, how often, how late, and what is
missing. As a map of the subsystems with lines between them, and a timeline of the messages.

**FirstBeep does not see this traffic today.** Only what crosses the ground link gets here. It can come in two ways:

| Source | What it takes |
|---|---|
| A bus monitor on the bench, such as a CAN adapter | The second link in [INTERFACES.md](INTERFACES.md). Complete and with exact times, but only on the bench |
| The spacecraft copies its bus messages into telemetry | Nothing new on the ground. Also works in orbit, but uses the downlink and can have gaps |

The add-on reads either one. What is special about your buses, such as identifiers and message names, stays in its
folder.

## Steps

Each ends with something that works.

1. **Listen and report back.** The server starts add-ons, sends them values, events and packets, and takes values.
   With an example, a test that kills it at random, and measurements that nothing gets slower.
2. **Pages.** An entry in the sidebar and a frame. With a small example that draws something.
3. **Recordings.** The same add-on reads a session that is over, as fast as it can.
4. **Bus analysis,** in a repository of its own, on made-up traffic of Pip-1. So it can also be shown in the demo.
5. **Packet formats.** The most delicate part, because every value depends on it. So it comes last.

## To decide first

- **Is JSON fast enough?** A line takes some microseconds. 1,000 packets a second are no problem, 10,000 need
  measuring. If not, raw packets get a second, binary way.
- **Should an add-on also run on another computer?** Proposed: not at first. It would need a way to sign in.
- **Which traffic does your satellite have inside?** CAN, UART, SpaceWire or a software bus, and with which
  protocol.
