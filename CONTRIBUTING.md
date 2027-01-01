# Working on FirstBeep

This page is enough to start. [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) explains how
the parts fit together, and [docs/SAFETY.md](docs/SAFETY.md) lists what must never go wrong.

**Contributions from outside are not taken yet.** They need a short [agreement](CONTRIBUTOR-AGREEMENT.md), which is
still a draft. Reports of mistakes and ideas are welcome.

## Where things are

| Folder | What it holds | May use |
|---|---|---|
| `crates/proto` | Packets and packet standards | nothing of ours |
| `crates/core` | Everything the app knows: mission, commands, traffic | `proto` |
| `crates/link` | Records, session database, and what the programs tell each other | |
| `crates/recorder` | The recorder. Keep it small, and keep packets' contents out of it | `link` |
| `crates/script` | Test scripts, and the program that runs one | `core`, `link` |
| `crates/server` | The server. It keeps nothing that a restart would lose | `core`, `link`, `users` |
| `crates/sim` | The simulated spacecraft, also as a program | `core` |
| `crates/tool` | The `firstbeep` command | `core`, `link`, `users` |
| `crates/users` | Who may sign in, and what each role may do | nothing of ours |
| `missions` | One folder for each spacecraft, see [missions/README.md](missions/README.md) | |
| `crates/ui` | The screens | all of them |
| `tests/browser` | Checks in a real browser | |

If code can be tested without a browser, it belongs in `core`, not in `ui`.

## House rules

1. **One idea per file,** normally under 400 lines. Functions stay under 60 lines and
   components under 100. The build refuses functions over 100.
2. **Lines up to 120 characters.** Run `cargo fmt`. In CSS, one declaration per line.
3. **Names say what a thing is.** Comments explain why, not what.
4. **Shipped code cannot stop on bad data.** `unwrap`, `expect`, `panic!` and `list[i]` do
   not compile outside tests. Return an `Option` or a `Result`.
5. **Every list that grows has a limit** in `crates/core/src/limits.rs`. Use `Bounded`.
6. **Each standard has its own files.** Header layouts are in `proto`, and everything else
   that differs is in `crates/core/src/mission/standards`. Nothing else asks which standard
   is in use. Screens ask for a label and for `capabilities()`.
7. **No abstraction without two users,** and no new dependency without a reason beside it.

## Leptos traps we fell into

| Do not | Because | Instead |
|---|---|---|
| Use `<A href>` | It listens to the address and is never released, so memory grows | `<a href>` |
| Call `use_ctx()` in an event handler | There is no context there, so the app crashes | Call it in the component and keep the result |
| Write `>` in an attribute without braces | The `view!` macro ends the tag there | `{move \|\| a > b}` |
| Read a signal from a late timer with `get()` | Its component may be gone | `try_get_untracked()` |

Class names are global. Search `crates/ui/styles` before you choose one.

## Run the checks

```sh
cargo fmt --check
cargo clippy --workspace --all-targets
cargo build --workspace             # the server's tests start the recorder
cargo test --workspace
tests/browser/run.sh                # everything, about 2 minutes
tests/browser/run.sh traffic        # one file
```

Run these after changes to live data, charts or anything that stays in memory:

```sh
cargo test -p firstbeep-recorder --test held_port -- --ignored --nocapture        # restarts under systemd
cargo test --release -p firstbeep-recorder --test speed -- --ignored --nocapture  # speed, SECONDS=600 for long
cargo test --release -p firstbeep-sim --test soak -- --ignored --nocapture   # 24 simulated hours
tests/browser/measure.sh            # speed on a processor slowed 6 times
tests/browser/measure.sh soak       # memory over 500 page changes
```

The browser scripts build into `~/.cache/firstbeep-build`. Set `FIRSTBEEP_CACHE` to change that.

## How to

**Add a parameter, command, app or report.** Edit a mission file, see
[docs/MISSION-FILE.md](docs/MISSION-FILE.md), and run `cargo run -p firstbeep-tool -- check <file>`.
The simulator and the tests name entries of the demonstration in
`crates/core/src/mission/demo/mod.rs`, in the order of its file. A test tells if they differ.

**Add a page.** Write a component in `crates/ui/src/pages`, add its route in `app.rs` and its
link in `shell/sidebar.rs`, and add its address to `PAGES` in
`tests/browser/specs/standards.spec.js`.

**Add a scenario to the public demo.** Put an entry into a file of `crates/demo/src/scenarios`, see
[docs/DEMO.md](docs/DEMO.md).

**Add a packet standard.** Three steps, and no screen needs to change:

1. `crates/proto/src/<name>.rs`: implement `PacketStandard` (the bytes), and add the
   standard to `Standard`.
2. `crates/core/src/mission/standards/<name>.rs`: implement `Profile` (the mission's message
   numbers, how command results and events are read, and the words of the "?" popovers).
3. List it in `profile_of` in `standards/mod.rs`.

The tests that go through `Standard::ALL` then cover it. Add packets worked out by hand from
the specification too, because a round trip alone cannot show a misread specification.

**Connect a real link.** Implement `DataSource` (`crates/core/src/source.rs`). It only
exchanges bytes.
