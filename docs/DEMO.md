# The public demo

FirstBeep for anyone with a browser: nothing to install, and no computer of ours has to run. It is the app as it
is. Only the server is replaced by a small one that runs in the background of the page and has a simulated
spacecraft: Pip-1, a small satellite that goes beep.

```sh
crates/demo/build.sh site            # builds it into the folder site
python3 -m http.server -d site 8000  # then open http://127.0.0.1:8000
```

## What visitors can try

Everything on every page, with an hour of history: commands, charts, packets, events, traffic, queues, runsheets,
procedures, test scripts, alerts, notes, the Bench editor, interfaces, all three packet standards, and handing over
control to a colleague who is made up. **Recordings** has two sessions with real flight software: one with cFS, in
which a test finds a heater that is stuck, and one with F´.

**Scenarios** are behind "Simulated data" at the top. Each plays for about a minute and says where to look. An
address can start one: `/?play=low-voltage`.

| Group | Scenarios |
|---|---|
| All goes well | First command, heater, ground pass, eclipse, turn, safe mode drill, commands for later, restart |
| Trouble on board | Low voltage, hot computer, empty battery, stuck heater, tumbling, fast wheel, busy processor, restarts, frozen sensor, no answer |
| Trouble with the radio link | Damaged packets, lost packets, weak signal, silence |
| Trouble on the ground | A colleague asks for control, slow network, values too old, broken connection, full disk, no recorder, strangers |

What only the real one can do: reach hardware, keep a recording, bring recordings in, sign people in, and run
scripts with loops and calculations. Where the demo cannot do something, it says so.

## How it is made

All of it is in `crates/demo`. The app knows nothing of it, and the real server neither.

```mermaid
flowchart LR
  A[The app, unchanged] <-- "WebSocket, fetch" --> J[web/demo.js]
  J <-- messages --> W[web/worker.js]
  W --> S[pretend server] --> C[simulated spacecraft]
  P[web/panel.js<br/>scenarios] --> J
```

- `web/demo.js` takes the place of the browser's `WebSocket`, and of `fetch` for what a server would answer.
- `src/server.rs` speaks the messages of the real server (`crates/link`). If those change, it does not compile
  any more, so the demo cannot fall behind.
- `web/panel.js` says on every page that the data is simulated.

**Add a scenario:** put an entry into the file it belongs to in `crates/demo/src/scenarios`. The panel, the tests and
the address follow from it. `cargo test -p firstbeep-demo` plays all of them to their end.

**Add a recording:** `crates/demo/pack.sh <recording.db> <name> <title>`. Anyone can read it once the demo is public.

## Publishing

`.github/workflows/demo.yml` builds the demo and shows it on GitHub Pages, only when someone starts it by hand. It
works in the folder that GitHub gives a repository, `https://<name>.github.io/<repository>/`, and on a domain of its
own. To build it for a folder yourself: `crates/demo/build.sh <output> /<repository>`.

Before the first time:

1. Under **Settings → Pages → Source**, choose **GitHub Actions**.
2. Under **Actions → Public demo**, press **Run workflow**.
