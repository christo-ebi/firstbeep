# Missions

Each folder describes one spacecraft or test bench. Everything about it is in there, so a folder can
be copied, or kept in git, as a whole.

```
cfs-pus/
  mission.kdl            the spacecraft: subsystems, apps, telemetry, commands and the link
  bench.kdl              what the Bench page shows
  alerts.txt             what the server watches, one condition a line
  runsheets/             one text file for each runsheet
    image-and-downlink.txt
  tests/
    power.star           test scripts, one file for each topic
    procedures.kdl       short tests, one line a step
```

Only `mission.kdl` is needed. The rest can be missing.

| File | Who writes it | When a change is seen |
|---|---|---|
| `mission.kdl` | **You.** FirstBeep never changes it | After `firstbeep reload` |
| `tests/*.star` | **You** | When the Tests page is opened |
| `tests/procedures.kdl` | **You** | After `firstbeep reload` |
| `runsheets/*.txt` | **The Runsheets page,** or you | When the page is loaded |
| `alerts.txt` | **Whoever types** `alert …` in the command box, or removes one on the Events page | At once. By hand: after `firstbeep reload` |
| `bench.kdl` | **The Bench page,** under "Customize" | At once on all screens. By hand: after `firstbeep reload` |

```sh
firstbeep check missions/cfs-pus   # names every mistake
firstbeep up missions/cfs-pus     # flight-software/demo.sh cfs-pus starts cFS as well
```

To start your own, copy `demo` or `cfs-pus` and change `mission.kdl`.
[docs/MISSION-FILE.md](../docs/MISSION-FILE.md) explains it, and
[docs/TEST-SCRIPTS.md](../docs/TEST-SCRIPTS.md) the tests.

| Folder | What it is |
|---|---|
| `demo` | A made-up spacecraft with a simulator. It is also built into the web page |
| `cfs-pus` | Twelve ECSS PUS apps inside NASA's cFS. The most complete example |
| `cfs` | NASA's cFS with its own packets |
| `fprime`, `fprime-pus` | NASA's F´ with its own packets, and with ECSS PUS apps inside |
