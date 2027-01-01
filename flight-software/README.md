# Flight software to try FirstBeep with

Real flight software that runs on this computer, so that FirstBeep has something to talk to. Nobody needs hardware.

```sh
./demo.sh cfs-pus     # then open http://127.0.0.1:8090
./demo.sh stop
```

The first time, this downloads and builds everything. cFS takes a minute or two, F´ some more.

| Demo | What you see |
|---|---|
| `cfs-pus` | NASA's cFS with twelve apps that speak ECSS PUS. The most complete one |
| `cfs` | NASA's cFS with its own packets |
| `fprime` | NASA's F´ with its own commands, events and channels |
| `fprime-pus` | F´ with two of the PUS apps |

You need Linux with systemd, `git`, `cmake`, `make`, a C++ compiler and, for F´, Python 3 with `venv`. FirstBeep itself
needs what the [README](../README.md) lists.

## What is where

| Folder | What it holds |
|---|---|
| `cfs/cFS` | NASA's cFS, unchanged. A git submodule |
| `cfs/firstbeep_defs` | What this cFS consists of, and which messages it sends |
| `cfs/apps/pus_app` | The cFS app around a PUS app. It only passes packets on |
| `fprime/fprime` | NASA's F´, unchanged. A git submodule |
| `fprime/Target` | An F´ deployment: a component with native commands, events and channels, a router, and the PUS apps |
| `pus/` | Twelve apps that speak ECSS PUS, for cFS and F´ alike. `app.cpp` connects AcubeSAT's services, and reports what becomes of a command |
| `pus/ecss-services`, `pus/etl` | AcubeSAT's PUS library and what it needs, unchanged. Git submodules |
| `pus/world` | The hardware behind the apps, simulated |
| `pus/src/alone.cpp` | All PUS apps in one program without flight software, on any ports. Good for trying scripts, several at once |
| `pus/try.py` | Checks two apps with packets made by hand, without any flight software |
| `tools/listen.py` | Shows what cFS sends, without FirstBeep. `listen_fprime.py` does the same for F´ |
| `build/` | Everything that is built. Delete it to start anew |

## Going to a newer version

The flight software is changed in no way, so a newer version is another commit of the submodule:

```sh
git -C cfs/cFS fetch --depth 1 origin tag v7.0.2
git -C cfs/cFS checkout v7.0.2
git -C cfs/cFS submodule update --init --depth 1     # only cFS has submodules of its own
rm -rf build/cfs && ./demo.sh cfs-pus                # try it, and run its tests on the Tests page
git add cfs/cFS && git commit
```

For F´, the versions of its tools in `fprime/build.sh` have to fit as well. If its commands, events or channels have
changed, make the mission anew with `firstbeep import-fprime`.

## The apps and the hardware behind them

| Subsystem | App | APID | Source |
|---|---|---|---|
| EPS | Power control, battery manager, power distribution | 0x101, 0x111, 0x121 | `eps`, `battery`, `lines` |
| OBC | Core software, mass memory | 0x100, 0x120 | `obc`, `store` |
| COM | X-band transmitter, S-band transceiver | 0x102, 0x112 | `xband`, `sband` |
| ADC | Attitude control, reaction wheels | 0x113, 0x103 | `attitude`, `wheels` |
| THM, PLD | Thermal control, camera | 0x104, 0x105 | `thermal`, `camera` |
| SIM | Test equipment, which would not fly | 0x1F0 | `checkout` |

The apps know nothing of each other. They share `World`, as real units share wires: the transmitter
draws current, and the power app measures it. It is made for a bench, not for a study: the battery has
half an amp hour, an orbit takes five minutes, and temperatures change within seconds.

| What draws | Current |
|---|---|
| Computer, S-band and the rest, always | 0.8 A |
| X-band transmitter: standby, 2 W, 4 W | 0.1, 1.15, 1.85 A |
| Three wheels: at rest, speeding up, at 3,000 rpm | 0.15, about 1.7, 0.33 A |
| Camera: ready, imaging | 0.2, 0.9 A |
| Battery heater | 0.8 A |

The test equipment breaks things: a short circuit in the transmitter, an amplifier without cooling, a
wheel with friction, a heater that is stuck on, half of the solar array lost, a weak radio signal, a
camera whose shutter does not open. It also sets the sun, the battery and the memory, and pushes the
spacecraft.

cFS runs all twelve. The F´ target has only power control and the core software.

## How PUS goes through cFS

CI_LAB puts every command on the software bus as it comes. The first two bytes are the message ID:
a command for APID `0x101` is message `0x1901`. The app that listens to it gives the whole packet to
its own PUS layer. What that layer answers goes to the bus as message `0x0901`, and TO_LAB sends it
to the ground. cFS never changes a byte, which matters because of the checksum: telemetry is sent
with `IsOrigination = false`.

## How PUS goes through F´

`PusRouter` sits between the UDP driver and the F´ stack. It looks at the APID of a command and gives
those for `0x100` and `0x101` to the PUS apps. Everything else goes on to F´, whose own packets have
APIDs below 8. The apps send their packets straight to the driver, because the framer of F´ would put a
second header in front.

Each PUS app is a library with hidden symbols. AcubeSAT's code keeps its state in global variables,
and two apps in one program would otherwise share them.

## What we learned about the real thing

- TO_LAB of cFS 7 sends to UDP port 2234. Older versions used 1235.
- TO_LAB sends nothing until it gets "enable output" with an address, also after a restart.
- On a PC, numbers inside cFS events and housekeeping have their lowest byte first.
- SAMPLE_APP does not count a function code that it does not know. It only sends an event.
- AcubeSAT's parser drops a command with a wrong checksum without any report.
- F´ 4.4 sends telemetry as channels, with up to 25 in a packet. Only the dictionary knows how long each is.
- Every datagram of F´ has 1,016 bytes: `ComAggregator` fills it up with an idle packet.
- Texts have 8 bytes of length in front in this build. The dictionary says so (`FwSizeStoreType`).
- `true` is 0xFF.
