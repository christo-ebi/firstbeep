# Test scripts

A test script sends commands, checks what comes back, and leaves a log with the recording. Scripts
are written in [Starlark](https://github.com/bazelbuild/starlark), which looks like Python.

Put them into the folder `tests` of the [mission](../missions/README.md), with names that end in `.star`:

```python
def test_heater_draws_current():
    "EPS-REQ-0121: the heater draws current"
    before = tm("EPS.BUS_I")
    send("EPS.SET_HEATER", state="ON")
    expect("EPS.BUS_I", above=before + 0.2, within=20)

def after():
    send("EPS.SET_HEATER", state="OFF")
```

- Every function whose name begins with `test_` is a test. The text below it is its title.
- Tests of one file are shown together, under the comment at the beginning of the file.
- The first thing that is not as expected ends the test as **failed**.
- `after()` runs after every test, also after one that failed or was stopped. Use it to leave the
  spacecraft as you found it.

Click a test on the **Tests** page to read what it will do, step by step, before you run it. This is
read from the script itself, so it cannot be out of date. **Script** shows the lines of the test, and
**Last run** what came of it. A function of your own is one step that opens; the text at its beginning
is its name.

Run tests on that page, or from the command line:

```sh
firstbeep test                          # all tests
firstbeep test heater                   # one script
firstbeep test heater:test_heater_goes_off
firstbeep test --junit results.xml      # for a build server
```

It ends with an error if a test does not pass.

## Functions

| Write | What it does |
|---|---|
| `send("EPS.SET_HEATER", state="ON")` | Sends a command and waits for its reports. Fails if it is refused, fails, or is not answered |
| `send(…, refused=True)` | The command must be refused before anything is done. If it is carried out, the test fails |
| `send(…, fails=True)` | The command must be carried out and report a failure |
| `send(…, critical=True)` | Needed for commands that are marked critical |
| `expect("EPS.BUS_V", above=27, below=29)` | Waits for a value like this. Also `equals=28.1` or `equals="ON"` |
| `tm("EPS.BUS_V")` | The newest value: a number, or the name of a state |
| `event("undervoltage", subsystem="EPS")` | Waits for an event of the spacecraft with this text |
| `wait(5)` | Lets 5 seconds pass |
| `log("Now the hard part")` | Writes into the log |
| `ask("Is the lamp on?")` | Asks a person. `True` for yes |
| `fail("The lamp is off")` | Ends the test as failed |

`within=30` changes how long `send`, `expect`, `tm`, `event` and `ask` wait, in seconds. The usual is
10, for `send` 120, and for `ask` an hour.

`ack=` and `at=` work as in the command box. A command whose argument is called `within`, `refused`,
`fails` or `critical` cannot be sent from a script.

**Only new data counts.** `expect`, `tm` and `event` look at what arrived after the last command, or
after the test began. A value from before the command is never taken for its result.

## Results

| Result | Meaning |
|---|---|
| Passed | Every step was as expected |
| Failed | A step was not. The log says which, with the line of the script |
| Stopped | A person pressed Stop. `after()` still runs. Pressing Stop again ends that too |
| Script mistake | The script is wrong. This says nothing about the spacecraft |
| Interrupted | The server or the recorder ended, or the connection was lost |

The log is part of the recording, so it can be read again later on the same page.

## Reports

A report shows what was run in a recording, as one page to print, to mail or to keep. It needs nothing
else, neither FirstBeep nor a network.

- **Report** beside a finished test, procedure or runsheet is about that one.
- **Test report** in the menu of a recording is about everything that was run in it.
- `firstbeep report <session.db> report.html` does the same without the screens. Add `--run <number>` for one.

The number of a run is that of its first record. It never changes, so you can refer to it.

A report has every step, the commands that were sent meanwhile with their bytes and what came of them, who
sent them, and the checksums of the recording and its mission file. **What weakens this** names lost and
damaged packets, restarts of the recorder, commands of others, and what the packet standard cannot tell.

Requirements come from titles such as `"EPS-REQ-0121: the heater draws current"`, and from `requirement=`
of procedures:

| A requirement is | When |
|---|---|
| Verified | All its tests passed when they were last run |
| Failed | One of them failed when it was last run |
| Not concluded | None failed, but one was stopped, interrupted, wrong in itself, or has no end |

A runsheet counts as completed only if all its lines were carried out. The checksum of a recording is only
given once it is closed. Giving the recording another name changes it.

## Good to know

- One script runs at a time. People can still send commands meanwhile, and their commands count too:
  in cFS, a command from someone else can be taken for the one of the script.
- A script that sends critical commands has to be started with a press and hold, or with
  `firstbeep test --critical`.
- Scripts cannot read files, reach the network, or use Python packages. There are no classes and no
  `try`. `f"{x}"`, lists, dictionaries, functions and `for` work.
- A script may use 64 MB of memory for its values and call functions 50 levels deep. Its program ends at 1 GB.
- After 200 lines, `log` slows down, and a line has at most 2,000 characters.
- A pass is as good as what the spacecraft reports. cFS only says that a command was accepted, so
  check the value it should change as well.
