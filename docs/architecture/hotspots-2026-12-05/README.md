# Hotspots, second report of the week of 2026-11-30: 10 files in open PRs, 7 new (#646)

## Summary

Decision: 10 of the 17 files are already being converted: the last four slices of the plan approved on #491 are open PRs (#629, #631, #632, #636), and this report was filed the day that plan's first six slices merged. Nothing new is decided for them. Of the 7 new files, one is a catch-all for the machine's API types and is split by concern; two hold a start-up function that is full (the server's start-up, and the loading of saved terminals), and each is cut into named steps so the next feature has a place to go; four hold no list, were touched by five small PRs each, and stay whole under a size limit.
Slices: one, built on this issue: the marks for all 7 files, the API types as a folder, the two functions cut into steps. No behaviour, wire name or test changes.
Open questions: (1) asked on #491 and still open: should the report leave out a file that an open PR of an approved plan already converts? This lane was started for 10 such files, and will be again next Monday if any of the four PRs is still open.

Status: proposed (architect lane, 2026-12-05), read on staging `a72b30fc`. The decision and the repo's `arch.toml`
lines: [adr.md](adr.md). File maps, signatures and who may call whom: [shapes.md](shapes.md). It continues
[the plan of #491](../hotspots-2026-11-30/README.md), which is not repeated here.

## Why there is a second report this week

```
  12-04  #491's plan goes to the owner; approved, its slices 1 to 9 are filed as #618 to #626
  12-05  slices 0, 1, 3, 6, 7, 8 merge; slice 0's merge closes #491
  12-05  the hotspots job finds no open report and files #646: 14 days of merged PRs, counted as before
         ├── 10 files: their slice is an open PR (2, 4, 5, 9), so they are still in the tree as they were
         └──  7 files: new on the list, each at 5 to 7 PRs (the threshold is 5)
```

The plan of #491 is being built: of its 26 files, 17 have left the list. The other 9, and one more that slice 4
also marks (`protocol_doc/main.rs`), leave when their PR merges.

## How it reads afterwards

**A PR that adds a background service** (as #606 did for the change stream, #354 for flows, #291 for the proxy)
writes the service in its own module and adds one statement to `start` in `crates/shed-server/src/serve.rs`.
`listen` reads as the server's life and is not edited:

```rust
async fn listen(paths: &Paths, sample_every: Duration, inherited: Option<Inherited>, again: Restart, doctor: Doctor) -> Result<(), Error> {
    let stop = stop_signals()?;
    let (listener, masters, early) = match inherited {
        Some(i) => (Some(i.listener), i.masters, i.early),
        None => (None, Vec::new(), Vec::new()),
    };
    let (registry, mut handovers) = load(paths, masters, again, doctor)?;
    let links = start(&registry, paths, sample_every).await?;
    let listener = open(paths, listener, early, &registry, &links)?;
    serving(&listener, &registry, &links, stop, &mut handovers).await;
    drain(&registry).await;
    Ok(())
}
```

**A PR that hands the registry something at start-up** (as #602 did with the doctor checks) adds the field and
its start value side by side in `crates/shed-server/src/registry/mod.rs`, and one line to `load` in `serve.rs`.
It does not open `registry/load.rs`, whose `Registry::load` reads:

```rust
pub(crate) fn load(path: &Path, socket: &Path, masters: Vec<OwnedFd>) -> io::Result<Self> {
    let file = read(path)?;
    let handed = file.handover.clone().filter(|h| h.format == crate::handover::FORMAT);
    let mut adopted = picked_up(path, socket, &file, handed.as_ref(), masters);
    end_left_over(path, file.terminals.iter().map(|s| &s.info).filter(|i| !adopted.contains_key(&i.name)));
    let mut registry = Self::new(path, socket);
    registry.events.resume(handed.as_ref().map_or(0, |h| h.seq));
    let cx = Revive::new(path);
    for saved in file.terminals {
        let term = adopted.remove(&saved.info.name);
        let entry = cx.entry(saved, term, &mut registry.events);
        registry.entries.insert(entry.info.name.clone(), entry);
    }
    drop_stray_histories(path, &registry.entries);
    write_state(path, &registry.state_file())?;
    Ok(registry)
}
```

**A PR that adds a fact to a held link** (as #607, #495 and #291 did) edits `Link` in
`crates/shed-proto/src/machine/link.rs`, a file of about 65 lines, where today it edits the file every other
machine type is in. A PR that adds a health measure edits `machine/stats.rs`. A PR that adds a new kind of
machine call adds `machine/<area>.rs` and two lines in `machine/mod.rs`. Callers see no change: `shed_proto::Link`, `shed_proto::machine::Link` and every other name
resolve as today.

**A PR that touches one of the four whole files** (`events.rs`, `registry/io.rs`, `faults.rs`,
`.gatekeeper/config.toml`) reads as today. When one reaches its limit, the next feature goes in a new file.

## The 17 files

Counts are the issue's: merged PRs / conflict-predicted / update rounds, of 117 merged PRs in 14 days.
"shared ≤ N" is the orchestrator's mark for a file many PRs touch by nature, held under N lines.

| file | counts | why it is hot | after | by |
|---|---|---|---|---|
| `crates/shed-proto/src/agents.rs` | 18 / 0 / 0 | `struct Provider`, a field per record key | `record/<key>.md`, `agents/` | #491 slice 2: #619, PR #629 |
| `crates/shed-proto/src/script.rs` | 14 / 0 / 0 | `in_script`, an arm per method | a `script:` key per method file; shared ≤ 160 | #491 slice 4: #621, PR #631 |
| `crates/shed-server/src/lane.rs` | 14 / 3 / 0 | 1,384 lines, several concerns | `lane/` by concern | #491 slice 9: #626, PR #636 |
| `crates/shed-proto/tests/protocol_doc/accounts.rs` | 10 / 0 / 0 | `example`, an arm per method | `examples/<method>.rs`; shared ≤ 80 | slice 4 |
| `crates/shed-server/src/drivers/acp.rs` | 10 / 0 / 0 | 1,250 lines, half of them tests | `drivers/acp/` | slice 9 |
| `crates/shed-server/src/registry/run.rs` | 10 / 0 / 0 | `Registry::run` is full | `registry/run/` by phase | slice 9 |
| `crates/shed-client/src/lib.rs` | 9 / 1 / 0 | `Calls`, a function per method | `src/calls/<method>.rs`; shared ≤ 110 | #491 slice 5: #622, PR #632 (green, waits its merge) |
| `crates/shed-proto/tests/protocol_doc/machine.rs` | 9 / 7 / 0 | `example`, an arm per method | `examples/<method>.rs`; shared ≤ 150 | slice 4 |
| `crates/shed-server/src/registry/acp.rs` | 9 / 0 / 0 | `Registry::emit`, an arm per event kind | `registry/emit.rs`; shared ≤ 120 | slice 9 |
| `crates/shed-server/src/serve.rs` | 7 / 0 / 0 | new: `listen` is the list of what the server starts, 96 lines of the 105 a function may have | `listen` in five named steps; shared ≤ 380 | this slice |
| `crates/shed-proto/src/machine.rs` | 6 / 0 / 0 | new: five areas in one file (exec, files, health, links, doctor); `Link` and `Sample` take a field per feature | `machine/` in four files and its `mod.rs`; `link.rs` shared ≤ 100, `stats.rs` shared ≤ 160 | this slice |
| `.gatekeeper/config.toml` | 5 / 0 / 0 | new: the one config file of the gate runner; the pin and the exception tables | shared ≤ 60 | this slice |
| `crates/shed-proto/tests/protocol_doc/main.rs` | 5 / 0 / 0 | the list of area files and their examples | shared ≤ 290 | slice 4 |
| `crates/shed-server/src/events.rs` | 5 / 0 / 0 | new: the event log, one concern; one of its PRs only added a field to a test value, one changed one line | shared ≤ 580 | this slice |
| `crates/shed-server/src/registry/io.rs` | 5 / 0 / 0 | new: read, send, keys, resize, 194 lines; its PRs changed different functions for unrelated features | shared ≤ 220 | this slice |
| `crates/shed-server/src/registry/load.rs` | 5 / 0 / 0 | new: `Registry::load` is 103 lines of 105 and names every field of `Registry`; three of its PRs changed one line each | `load` in steps, the fields' start values in `mod.rs`; shared ≤ 420 | this slice |
| `crates/shed/tests/machines/faults.rs` | 5 / 0 / 0 | new: the link fault tests, one topic; link work (#319, #487) changes several of them at once | shared ≤ 340 | this slice |

## Statecharts

The server, from start to exit. `listen` after the slice is this chart, a step a function:

```
  start ── another server answers the socket, or holds the lock ──▶ refused (AlreadyRunning)
    │
    ▼
  load ────▶ start ────▶ open ────▶ serving ── SIGTERM or SIGINT ──▶ drain ──▶ exit 0
    │          │           │          │  ▲
    └── error ─┴── error ──┴─▶ exit   │  │ the new server could not take over:
           with the error             ▼  │ the terminals are watched again, the reason goes to stderr
                                  handing over ── the new server took over ──▶ this process is replaced
```

- `load`: the saved terminals, and what the CLI hands the registry (providers folder, doctor checks, restart).
- `start`: every background task, a statement each, in start order (upkeep, stats, links, accounts, flows,
  proxy, inside socket).
- `open`: the main socket, the ready line, the connections the old server queued.
- `drain`: the state is saved, lanes are released, the other terminals end.

A saved terminal, as `Revive::entry` loads it:

```
                    ┌─ its pty was handed over, or its bridge lends it ──▶ adopted   (running, same pid)
  saved `running` ──┤
                    └─ not adopted: its left-over processes are ended (unless the host rebooted since the save)
                         ├─ `keep`: the user's shell starts in its place ──▶ respawned (running, `started` event)
                         │                  └─ it does not start ──▶ exited (no exit code)
                         └─ not `keep` ──▶ exited (no exit code)
  saved `exited` ──▶ exited (its time of exit kept; none saved: now)
```

A listed file, as on 2026-11-16: it leaves the list as gone (moved or split), frozen, or shared under a limit;
a shared file at its limit sends the next feature to a new file, and only an ADR raises a limit.

## The slice

| # | what | files leaving the list | queue marks |
|---|---|---|---|
| 10 | marks for 7 files; `shed-proto`: `machine/` by concern; `shed-server`: `listen` and `Registry::load` in steps | 7 | `--refactor`, on this issue |

It moves about 275 lines and changes the body of two functions. It edits no file the four open slices edit
except the repo's `arch.toml`, so it waits for none of them (#629 adds one line to `.gatekeeper/config.toml`, which
this slice only marks). No test is edited, moved or added: the tests of `load.rs` stay where they are and pass
unchanged, which is the proof that the cut kept behaviour.
