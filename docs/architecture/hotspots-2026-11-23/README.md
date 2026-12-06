# Hotspots, week of 2026-11-23: the lists the last split left by hand (#424)

## Summary

Decision: the 24 files are hot for four reasons. Eight still hold a list that every feature adds a line to (the keys of an agent record, the client's call per API method, which methods a script may call, the example per method, and a copy of that last list in a doc): each becomes a folder with one file per entry that the build collects, as API methods and commands already are. Eight are one large file that an epic (accounts, hosts, lanes) kept editing: each is split by concern. One doc is split by topic. Six are small or one concern and stay whole under a size limit. One is already deleted.
Slices: (0) marks, the releases doc by topic, the copied list deleted: 8 files leave the list, no product code moves; (1) shed-proto's lists as files; (2) shed-proto's account and terminal types by concern; (3) the client's calls as files; (4) each built-in agent record as a folder of parts; (5) the account store, checks and server code by concern; (6) starting a run, the lane and the ACP driver by concern.
Open questions: (1) the client's calls become small files that a build step joins back into the one interface the orchestrator and cooee import, so both build unchanged (recommended); the plainer layout, one small interface per area, would change an import line in both repos: which? (2) each run option still reaches the lane's own process as its own variable; one typed value would end that but changes how saved terminals restart, so it is not in this plan: file it as its own issue?

Status: proposed (architect lane, 2026-11-29), read on staging `3daac343`. The decision and the repo's `arch.toml`
lines: [adr.md](adr.md). File formats and file maps: [shapes.md](shapes.md). Who may call whom:
[boundaries.md](boundaries.md). It continues [the plan of 2026-11-16](../hotspots-2026-11-16/README.md), whose rule
(a row is a file) and whose collector (`build/collect.rs`) it reuses.

## How it reads afterwards

**A PR that adds a key to the agent record, `stale_lock`,** adds these files and edits no line another PR shares:

| file | holds |
|---|---|
| `crates/shed-proto/record/stale_lock.md` | the key's type, then its one line of prose |
| `crates/shed-proto/src/agents/record.rs` | the `StaleLock` type (or its area's own file) |
| `crates/shed-catalog/providers/claude/stale_lock.toml` | the key's values for that agent |
| `crates/shed-server/src/stale_lock.rs` | the code that reads it |

There is no field to add to `struct Provider` and no section to append to `claude.toml`. A part that sets a key with
no key file fails the catalog's test, naming the part and the key; a key set by two parts of one record does too.

**A PR that adds a method, `account.answer`,** adds, beside what the plan of 2026-11-16 already made a file each:

| file | holds |
|---|---|
| `crates/shed-proto/methods/account_answer.md` | one more key, `script: refused` |
| `crates/shed-proto/tests/protocol_doc/examples/account_answer.rs` | its golden example |
| `crates/shed-client/src/calls/account_answer.rs` | its typed call |

There is no arm to add to `in_script`, no row to rewrite in the script README, no arm in an area's `example` and no
function to insert in `Calls` under an import list that reflows. A method file with no `script:` key, or with no
example file, does not build.

**A PR that adds a run option** edits `RunParams` in `shed-proto/src/terminal/run.rs`, one sentence in
`methods/run.md`, and the phase it belongs to under `shed-server/src/registry/run/` (a new file when it is a new
phase, plus one line in `run/mod.rs`). Two such PRs still meet in `RunParams` and `run/mod.rs`, on different lines;
today both edit one 103-line function that may be 105.

**A PR that adds a fact to an account** edits `Account` in `shed-proto/src/accounts/account.rs`, `Reading` in
`shed-accounts/src/store/reading.rs` and `Store::account` in `store/account.rs`. It no longer edits the two test
fixtures that name every field of `Account`.

**Other rows:** a release topic is `docs/releases/<topic>.md`; a probe of an account is a file under
`shed-accounts/src/check/`; a lane test goes in its topic's file under `shed-server/src/drivers/acp/tests/`.

## The 24 files

Counts are the issue's: merged PRs / conflict-predicted / update rounds, of 111 merged PRs in 14 days. Why each is
hot was counted on staging's first-parent history since 2026-11-15, by the function each hunk falls in. "shared ≤ N"
is the orchestrator's mark for a file many PRs touch by nature, held under N lines.

| file | counts | why it is hot | after | slice |
|---|---|---|---|---|
| `crates/shed-proto/src/agents.rs` | 12 / 2 / 0 | `struct Provider`, a field per record key: 14 of its 16 commits edited it | keys in `record/<key>.md`, collected; the rest in `agents/record.rs` and `agents/list.rs` | 1 |
| `crates/shed-client/src/lib.rs` | 9 / 6 / 0 | `Calls`, a function per method, under one import list that every PR reflows | `src/calls/<method>.rs`, collected; `lib.rs` shared ≤ 110 | 3 |
| `ci/cap.toml` | 8 / 0 / 2 | the line cap, raised by hand | deleted with the cap by #430: nothing to do | none |
| `crates/shed-accounts/src/store.rs` | 8 / 7 / 0 | paths, readings, the account's view and spend in one `impl`; `Store::account` took 8 of its 12 commits | `store/` by concern | 5 |
| `crates/shed-catalog/providers/claude.toml` | 8 / 0 / 0 | one record, a section per feature | `providers/claude/<part>.toml`, collected | 4 |
| `crates/shed-proto/src/accounts.rs` | 8 / 0 / 0 | record sections, the account, money, params and readers in 827 lines | `accounts/` by concern; `account.rs` shared ≤ 180 | 2 |
| `crates/shed-server/src/lane.rs` | 8 / 0 / 1 | state, input, what the agent says, the account switch, the judge and the bridge process in 1,019 lines | `lane/` by concern; `mod.rs` shared ≤ 360 | 6 |
| `docs/architecture/script/README.md` | 8 / 1 / 0 | a copy of every method's script class in one table row; 7 of its 10 commits rewrote that row | the copy and the test that compares it deleted (`skill/script/methods.md` is generated with it); frozen | 0 |
| `crates/shed-accounts/src/check.rs` | 7 / 0 / 0 | the status, usage, balance, drift and limit probes in one file | `check/`, a probe a file | 5 |
| `crates/shed-proto/tests/protocol_doc/accounts.rs` | 7 / 5 / 0 | a `match` of examples, and a fixture that names every `Account` field | `examples/<method>.rs`, collected; the fixture on defaults, shared ≤ 80 | 1 |
| `crates/shed-server/src/accounts.rs` | 7 / 4 / 0 | login, spend and the beat in one file | `accounts/` by concern | 5 |
| `crates/shed-server/src/registry/run.rs` | 7 / 5 / 0 | `Registry::run`: every commit since the file was made edited it; it is 103 lines of the 105 a function may have | `registry/run/` by phase; `mod.rs` shared ≤ 120 | 6 |
| `docs/releases.md` | 7 / 0 / 0 | six topics in one file | `docs/releases/<topic>.md`; the intro is `README.md`, frozen | 0 |
| `.github/workflows/ci.yml` | 6 / 0 / 0 | 26 lines that call gatekeeper; every bump edits the pin | shared ≤ 40 (the gates are files already) | 0 |
| `crates/shed-proto/src/script.rs` | 6 / 0 / 0 | `in_script`, a list of every method: every PR since the file was made edited it | a `script:` key in each method file; shared ≤ 160 | 1 |
| `crates/shed-proto/src/terminal.rs` | 6 / 0 / 0 | `RunParams`, `TerminalInfo`, `State`: a field per run option | `terminal/` by concern; `run.rs` shared ≤ 150, `info.rs` ≤ 180 | 2 |
| `crates/shed-proto/tests/protocol_doc/machine.rs` | 6 / 7 / 1 | a `match` of examples | `examples/<method>.rs`; its fixtures shared ≤ 150 | 1 |
| `crates/shed-server/src/drivers/acp.rs` | 6 / 0 / 1 | the driver, and 550 lines of lane tests under it | `drivers/acp/`: the driver by concern, the tests by topic | 6 |
| `crates/shed-server/src/drivers/launch.rs` | 6 / 0 / 1 | `bridge`: every PR since the file was made edited it; one concern, 152 lines | shared ≤ 170 (open question 2) | 0 |
| `.github/workflows/release.yml` | 5 / 0 / 0 | one pipeline whose jobs need each other; the 5 PRs are its whole life | shared ≤ 230 | 0 |
| `crates/shed-accounts/src/choice.rs` | 5 / 2 / 0 | its test fixture names every `Account` field: every PR since the file was made edited it | the fixture on defaults; shared ≤ 320 | 5 |
| `crates/shed-proto/tests/protocol_doc/main.rs` | 5 / 9 / 0 | the chain that asks each area for an example | the table is built; shared ≤ 290 | 1 |
| `crates/shed-server/src/dispatch.rs` | 5 / 0 / 0 | the gates before a handler: one concern, half of it tests | shared ≤ 480 | 0 |
| `crates/shed-server/src/machines.rs` | 5 / 0 / 0 | the machines file and the ssh link, 557 lines | shared ≤ 610 | 0 |

## Statecharts

A listed file (as on 2026-11-16):

```
            its slice merges
  listed ───────────────────────┬─▶ gone      (moved into a folder; the new files start at zero)
                                ├─▶ frozen    (an old list: a PR that adds a line fails, naming the folder)
                                └─▶ shared    (under its limit)
  shared ── reaches its limit ──▶ the next feature goes in a new file; only an ADR raises a limit
  gone ──── a new file is listed again ──▶ it was cut along the wrong line: the next report says so
```

A row, from file to running code:

```
  file added to a collected folder
        │ cargo build (the folder changed, so the build script runs again)
        ▼
  read ── a method file with no `script:` key, a key file with no `type:` ──▶ build fails, naming the file
        │
        ▼
  table written to OUT_DIR ── a method with no example ──▶ compile error in the test, naming the method
        │
        ▼
  compiled in ── `just generate` ──▶ docs/protocol.md, docs/shed.openrpc.json, skill/script/methods.md
```

An agent record, from parts to the value the server reads:

```
  providers/<agent>/*.toml ── build ──▶ built in, part by part
        │ Catalog::built_in joins the parts of one agent
        ├── a key set by two parts ──▶ refused, naming both parts   (the catalog's test fails)
        ├── a key with no record/<key>.md ──▶ refused, naming the part (the catalog's test fails)
        ▼
  the built-in record
        │ <config>/providers/<agent>.toml, one file, set over it key by key (as today)
        ├── a bad host file ──▶ listed by `shed doctor`, skipped (as today)
        ▼
  Provider
```

## Slices

| # | what | files leaving the list | queue marks |
|---|---|---|---|
| 0 | marks; `docs/releases/`; the script README's copied list and its test deleted | 8 | plain |
| 1 | `shed-proto`: `record/`, the `script:` key, `examples/`; `agents/` in two files | 5 | `--serial` |
| 2 | `shed-proto`: `accounts/` and `terminal/` by concern | 2 | `--refactor --serial` |
| 3 | `shed-client`: `src/calls/`, its build script, the rows' format gate | 1 | `--serial` |
| 4 | `shed-catalog`: every built-in record a folder of parts | 1 | plain |
| 5 | `shed-accounts`: `store/`, `check/`; `shed-server`: `accounts/`; the fixtures on defaults | 4 | `--serial` |
| 6 | `shed-server`: `registry/run/`, `lane/`, `drivers/acp/` | 3 | `--refactor --serial` |

Slice 0 moves no product code and can start now. Slice 2 follows slice 1 (both move `shed-proto` types, and slice 1
gives `Account` its `Default`, which slice 5's fixture needs). Slices 3, 4 and 6 depend on nothing. Each of 1 to 6
waits for the open PRs that edit its files, so each open PR pays at most one update round per slice. Each move is
checked with `git diff --color-moved=dimmed-zebra` and `cargo test --workspace` listing the same tests before and
after. Slices 1, 3, 4 and 5 are not `--refactor`: the record's keys come out in name order in the generated docs,
one test is deleted and two fixtures change.
