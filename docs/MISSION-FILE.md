# The mission file

A mission file tells FirstBeep what your spacecraft consists of: subsystems, apps, telemetry and
commands. It is written in [KDL](https://kdl.dev), which any text editor can open.
[missions/demo/mission.kdl](../missions/demo/mission.kdl) is a complete example.

This file is yours: FirstBeep never changes it. Tests, runsheets and what the screens show have files of
their own in the same folder, see [missions/README.md](../missions/README.md).

Check a file before you use it. Every mistake is named with its line, not only the first one:

```sh
firstbeep check missions/demo
```

For F´, let FirstBeep write the first version from the dictionary that the F´ build makes:

```sh
firstbeep import-fprime build-artifacts/.../TopologyDictionary.json mission.kdl
```

Then add the link, units of measurement and limits, which are not in a dictionary.
[missions/fprime/mission.kdl](../missions/fprime/mission.kdl) was made this way.

## The shape of a file

```kdl
mission "FlatSat" standard="pus" {
    about "The flight model of our first satellite, on the table in lab 2"
}

subsystem "EPS" name="Electrical Power" {
    app "PCU" name="Power control" apid=0x101 {
        param "BUS_V" name="Bus voltage" type="u16" scale=0.001 unit="V" { warning 24 32; alarm 22 33.6; }
        param "HEATER" name="Heater" type="u8" { states "OFF" "ON"; }
        report 1 name="Housekeeping" period=1 { values "BUS_V" "HEATER"; }
        event 3 "Undervoltage" shows="BUS_V"
        command "SET_HEATER" title="Switch heater" function=1 {
            arg "state" type="u8" { choice "OFF" "ON"; }
        }
    }
}
```

Lines end where they end, or with `;`. Comments start with `//`. Yes and no are `#true` and
`#false`. Numbers can be written as `0x101`.

People type the names of subsystems, apps, parameters, commands and arguments, so these have only
letters, digits and `_`.

## mission

| Write | Meaning |
|---|---|
| `standard="pus"` | Or `"cfs"`, `"fprime"` |
| `about "…"` | What this spacecraft is, in a sentence or two. The Bench page shows it under the name |
| `byte-order="little"` | Values start with the lowest byte. The usual is `"big"`. cFS on a PC is little, and so are the numbers in its events |
| `link "udp" ip="…" tm-port=1235 tc-port=1234` | Where telemetry arrives and commands go |
| `failure 4 "Not allowed in SAFE"` | What a failure code in the reports of a command means |
| `on-start raw="18 80 …"` | Inside `link`: a packet to send when the link starts, and again while the spacecraft is silent |
| `start-again=#false` | On the `link` line: do not send it again by itself |

**Settings of the standard,** in braces after `mission`. All can be left out:

```kdl
pus source-id=1 report-id-bytes=2 event-id-bytes=2 function-id-bytes=1 step-id-bytes=1 {
    time "cuc" coarse=4 fine=2 epoch="2000-01-01"
}
cfs epoch="1980-01-01"
fprime dispatcher=0x01000000 text-length-bytes=8
```

`dispatcher` is the base ID of `Svc.CmdDispatcher`, whose events tell what became of a command.
`text-length-bytes` is the size of `FwSizeStoreType`, which stands in front of every text. It depends on
how F´ is built.

`step-id-bytes` is the size of the step in reports of progress, TM[1,5] and TM[1,6]. Without it,
FirstBeep expects no step there.

| PUS time | Meaning |
|---|---|
| `time "cds" epoch="1958-01-01" preamble=#true` | Days and milliseconds. This is the usual |
| `time "cuc" coarse=4 fine=2 epoch="…"` | Seconds and a binary fraction |
| `time "count" bytes=4 tick=0.1 epoch="…"` | A count of any length of time, in seconds |

## subsystem and app

| Write | Meaning |
|---|---|
| `origin="hardware"` | Or `"simulator"`, `"absent"` |
| `hero="BUS_V"` | Parameter shown first. Otherwise the first one |
| `link`, `model`, `firmware`, `owner`, `about` | Texts for the subsystem's page, each on its own line |
| `apid=0x101` | PUS. For cFS, write the command message ID instead: `mid=0x1882` |
| `base=0x10005000` | F´: base ID of the component |
| `event-name="SAMPLE_APP"` | cFS: the name the app signs its events with |
| `services 1 3 5 8 17` | PUS services, for the subsystem's page |
| `scheduler=#true` | This app keeps time-tagged commands |

## param

`type` is `u1` to `u64`, `i1` to `i64`, `f32` or `f64`. Types of less than 8 bits share bytes.
The value shown is *number in the packet × scale + offset*.

| Write | Meaning |
|---|---|
| `unit="V"`, `decimals=2` | How it is shown |
| `states "OFF" "ON"` | Names for 0, 1, 2 … Use `states OFF=0 ON=5` for other numbers |
| `warning 24 32`, `alarm 22 33.6` | Lowest and highest good value. One side only: `alarm high=60` |
| `calc="BUS_V * BUS_I"` | In no packet: worked out on the ground from others, see below |

**When a limit counts.** Every value is compared with its limits, however quickly they come. An event is raised once
three values in a row are beyond a limit, so that one odd value does not flood the list, and is over after three good
ones. A value that is only sent when it changes (`period=0`) counts at once. Exactly on a limit is still good.

**Precision.** Values are kept with 64 bits, as about 16 digits. Whole numbers above 9 007 199 254 740 992 are rounded
on the screens, but exact in CSV exports and in commands. A state number without a name is shown as `? (9)`.

**Values that are worked out** have no `type`. They have limits, charts and alarms like any other:

```kdl
param "POWER" name="Power" unit="W" decimals=1 calc="BUS_V * BUS_I" { warning high=110; }
param "SPREAD" unit="°C" decimals=1 calc="abs(THM.TOP_T - THM.SIDE_T)"
```

A formula can have numbers, parameters, `+ - * /`, brackets, `abs(a)`, `min(a, b)` and `max(a, b)`. It is worked out
once a second. If one of its values is missing or too old, there is no result, rather than a wrong one. A formula can use
another one that stands above it. Exports to CSV contain only what was in packets.

## report

`report 1` is the structure ID (SID) in PUS. For cFS write `report mid=0x0883`, for F´ `report packet=4` (`Svc.TlmPacketizer`) or
`report channel=0x10003000` (`Svc.TlmChan`, the usual).

| Write | Meaning |
|---|---|
| `values "BUS_V" "HEATER"` | In this order, without gaps. `values "*"` means all of the app |
| `skip 2`, `skip bits=4` | Bytes or bits that are not used |
| `block=96` | Instead of values: bytes that are only shown and counted |
| `text=#true` | F´ channels: a text. It is not shown, but what follows it in the packet can be read |
| `period=5` | Usual seconds between two reports. A value is stale after two and a half of them, and after 2.5 s if they come more often than once a second |
| `period=0` | Only sent when something changes. The last value stays, as long as anything is received. Usual for channels |

cFS housekeeping starts with the two command counters. FirstBeep expects them, so leave them out.

## command

A command needs one of these numbers:

| Write | For |
|---|---|
| `function=1` | PUS: function 1 of service 8 |
| `service=6 type=5` | PUS: any other request |
| `code=2` | cFS: function code |
| `opcode=0x10005001` | F´ |
| `does="ping"` | The standard's connection test. Others: `set-report-period`, `enable-schedule`, `disable-schedule`, `reset-schedule`, `delete-scheduled`, `report-schedule` |

`critical=#true` asks for a press and hold. `shows="BUS_V"` names the parameter to look at afterwards.

| Argument | Example |
|---|---|
| One of several words | `arg "state" type="u8" { choice "OFF" "ON"; }` |
| A number | `arg "limit" type="i16" scale=0.1 unit="A" { range -10 10; }` |
| A text of fixed length | `arg "file" type="text" bytes=64` |
| A text with its length in front (F´) | `arg "text" type="string" bytes=40` |

A number that can have a fraction needs its `range`. `default` and `help` can be added to all.

## event

`event 3 "Undervoltage" shows="BUS_V"`. In PUS the number belongs to its app, so two apps can use
the same. F´ packets have neither the text of an event nor how serious it is, so there you add both. The
arguments go into the braces, as in FPP:

```kdl
event 0x10003001 "OverCurrent" severity="WARNING_HI" text="{.3f} A is above the limit of {.3f} A" {
    arg "current" type="f32"
    arg "limit" type="f32"
}
```

## bench.kdl

What the Bench page shows, and in what order. **Customize** on that page writes this file. Without it the
page shows the tiles and a card for each subsystem.

```kdl
show "EPS" "BUS_V" "BUS_I" "HEATER"
card kind="tiles" size="l"
card "EPS.BUS_I" kind="trend" size="m" minutes=60
card "EPS.BUS_I" kind="again" size="s" command="EPS.SET_HEATER"
```

| Write | Meaning |
|---|---|
| `show "EPS" "BUS_V" …` | These parameters of a subsystem have a tile, in this order. Without any `show`, all have one |
| `card "EPS.BUS_V" … kind="…"` | A card, and the parameters on it |
| `size="s"`, `"m"`, `"l"` | One, two or three columns wide |
| `minutes=60` | How far it looks back, at most 240. For `orbit`, how long one orbit takes |
| `command="EPS.SET_HEATER"` | Only for `again` |

The kinds are `tiles`, `value`, `limits`, `watch`, `movers`, `trend`, `compare`, `ranges`, `spread`, `pair`, `outlook`,
`states`, `health`, `packets`, `commands`, `tests`, `again`, `usual`, `after`, `drift`, `answer`, `duty`, `orbit`,
`rhythm` and `many`. The [user guide](USER-GUIDE.md#your-own-bench-page) says what each is for. Files of the first
version, with lines such as `card "EPS" "BUS_V"`, are still read.

It only chooses what is on that page. Everything is still received, checked and recorded, and a
parameter without a tile appears while it is out of limits. Parameters added to the mission later are
not shown until they are chosen. Names that do not exist any more are left out, and `firstbeep check` lists
them.

## tests/procedures.kdl

```kdl
procedure "EPS-T-014" name="Heater switching" requirement="EPS-REQ-0121" subsystem="EPS" {
    step "EPS.SET_HEATER state=ON expect BUS_I > 1.9 in 15s"
}
```
