# Hotspots, week of 2026-11-30: the approved plan was not built, and 11 new files (#491)

## Summary

Decision: 15 of the 26 files were decided by the plan approved on 2026-11-29 (#424). Only its first slice was built; its other six were never filed as issues, so the same files are listed again, larger. That plan stands, checked against today's code and cut into smaller slices. Of the 11 new files: event kinds and `shed account` actions become one file each, joined by the build; three test files become folders by topic; three docs are split by topic, and their two hand-kept copies of the agent record's key list become one page; the code that applies an event to a terminal gets its own file; one agent record is covered by the old plan; one driver file stays whole under a size limit.
Slices: (0) docs, tests and marks, no product code: 7 files leave the list; then the lists: (1) event kinds, (2) record keys, (3) record parts, (4) each method's script class and example, (5) client calls, (6) account actions; then the large files by concern: (7) API types, (8) accounts, (9) the run path.
Open questions: (1) slices 1 to 9 each need their own issue, as #246's had and #424's did not: file all nine now, in this order (recommended), or name the ones to drop? (2) the weekly report will list these files until their slice merges: should a report whose files this plan covers skip its architect lane?

Status: proposed (architect lane, 2026-12-04), read on staging `a10e7870`. The decision and the repo's `arch.toml`
lines: [adr.md](adr.md). File formats and file maps: [shapes.md](shapes.md). Who may call whom:
[boundaries.md](boundaries.md). It continues [the plan of 2026-11-23](../hotspots-2026-11-23/README.md): what that
plan decided is not repeated here, only what changed since.

## Why the same files are listed again

```
  a slice is approved ──▶ filed as its own issue ──▶ queued ──▶ merged: its files leave the list
          │
          └── no issue ──▶ nothing builds it ──▶ its files are listed again, a week larger
```

| plan | slices | filed as issues | built |
|---|---|---|---|
| #116, hotspots by domain | several | one issue for all | not its later slices |
| #246, 2026-11-16 | 0 to 5 | slice 0 on #246, 1 to 5 as #248 to #252 | all six |
| #424, 2026-11-23 | 0 to 6 | slice 0 on #424, which its merge closed | slice 0 |

Since #424 was approved, `store.rs` went from 675 to 1,067 lines, `lane.rs` from 1,019 to 1,312, shed-proto's
`accounts.rs` from 827 to 990 and `drivers/acp.rs` from 1,122 to 1,222. Six functions that hold a list are within
five lines of the 105 a function may have: `Registry::run` (104), `Lane::input` (104), the two `example` tables
(103, 101), `Registry::emit` (100) and `shed account`'s `run` (100).

## How it reads afterwards

**A PR that adds an event kind, `spawned`** (as #481 does today) adds one file and edits no shared line:

| file | holds |
|---|---|
| `crates/shed-proto/src/events/server/spawned.rs` | the kind: its doc line and its fields |

There is no variant to append to `EventKind`, no arm in `is_acp` and no sentence in `Event`'s doc. A kind the
bridge emits goes under `events/acp/` instead. If the event changes what `get` shows of the terminal, the PR also
adds one function and one arm in `crates/shed-server/src/registry/emit.rs`.

**A PR that adds an account action, `shed account rename`,** adds:

| file | holds |
|---|---|
| `crates/shed/src/cmd/account/rename.rs` | its `Args` and its `run` |

There is no variant in `Action` and no arm in a 100-line `run`.

**A PR that adds a record key, `stale_lock`,** adds, beside the four files the plan of 2026-11-23 names
(`record/stale_lock.md`, its type, `providers/claude/stale_lock.toml`, the code that reads it):

| file | holds |
|---|---|
| `crates/shed-catalog/tests/records/stale_lock.rs` | the test of its built-in values, and one `mod` line in `main.rs` |

It edits no doc: `docs/acp/record-keys.md` is written from the key files by `just generate`.

**A PR that adds a fact to an account** (an end date) adds `crates/shed-accounts/src/store/ends.rs` and
`docs/accounts/<topic>.md`, and edits one field each of `Reading` and `Account` and one line of `Store::account`.
Those three stay the places where account facts meet.

**Other rows** are as the plan of 2026-11-23 has them: a method's script class and example, a client call, a
record part, a run option, a probe.

## The 26 files

Counts are the issue's: merged PRs / conflict-predicted / update rounds, of 114 merged PRs in 14 days. "#424" in
the last column but one means the plan of 2026-11-23 decided it and today's code agrees; what changed is named.
"shared ≤ N" is the orchestrator's mark for a file many PRs touch by nature, held under N lines.

| file | counts | why it is hot | after | slice |
|---|---|---|---|---|
| `crates/shed-proto/src/agents.rs` | 16 / 0 / 0 | `struct Provider`: 43 fields, one per record key | #424: `record/<key>.md`, collected; `agents/record.rs`, `agents/list.rs` | 2 |
| `crates/shed-catalog/providers/claude.toml` | 14 / 0 / 0 | one record, a table per feature, 190 lines | #424: `providers/claude/<part>.toml`; two more parts | 3 |
| `crates/shed-accounts/src/store.rs` | 13 / 0 / 0 | 1,067 lines; since #424 end dates, auth failures and daily totals joined paths, readings, the view and spend | #424: `store/`, now seven files | 8 |
| `crates/shed-server/src/lane.rs` | 12 / 1 / 0 | 1,312 lines; `Lane::input` is 104 lines | #424: `lane/` by concern; two more files | 9 |
| `crates/shed-proto/src/accounts.rs` | 11 / 0 / 0 | 990 lines, five concerns | #424: `accounts/` in six files; `account.rs` shared ≤ 250 | 7 |
| `crates/shed-server/src/accounts.rs` | 11 / 0 / 0 | login, usage and the beat in one file | #424: `accounts/` in four files | 8 |
| `crates/shed-accounts/src/check.rs` | 10 / 0 / 0 | five probes in one file | #424: `check/`, a probe a file | 8 |
| `crates/shed-client/src/lib.rs` | 10 / 0 / 0 | `Calls`: 55 functions under one import list of 60 names | #424, as the owner answered: `src/calls/<method>.rs`, joined by the build; shared ≤ 110 | 5 |
| `crates/shed-catalog/tests/catalog.rs` | 9 / 0 / 0 | new: three catch-all tests that every new key or agent adds an assert to | `tests/records/`, a file per key or topic | 0 |
| `crates/shed-proto/tests/protocol_doc/accounts.rs` | 9 / 0 / 0 | `example`, an arm per method, 101 lines; a fixture that names every `Account` field | #424: `examples/<method>.rs`; shared ≤ 80 | 4 |
| `crates/shed-server/src/registry/run.rs` | 9 / 0 / 0 | `Registry::run`, 104 lines | #424: `registry/run/` by phase | 9 |
| `crates/shed-server/src/drivers/acp.rs` | 8 / 0 / 0 | 1,222 lines, half of them lane tests | #424: `drivers/acp/`; attachments in their own file | 9 |
| `crates/shed-accounts/src/choice.rs` | 7 / 0 / 0 | its fixture names every `Account` field | #424: the fixture on defaults; shared ≤ 320 | 8 |
| `crates/shed-proto/src/script.rs` | 7 / 0 / 0 | `in_script`, an arm per method | #424: a `script:` key in each method file; shared ≤ 160 | 4 |
| `crates/shed-proto/src/terminal.rs` | 7 / 0 / 0 | `RunParams`, `TerminalInfo`: a field per run option | #424: `terminal/` in four files | 7 |
| `crates/shed/src/cmd/account.rs` | 7 / 0 / 0 | new: `Action`, an entry per action, and `run`, an arm per action, 100 lines | `cmd/account/<action>.rs`, collected; shared ≤ 30 | 6 |
| `crates/shed-catalog/providers/antigravity-acp.toml` | 6 / 0 / 0 | new: as `claude.toml` | #424 (every built-in record): `providers/antigravity-acp/<part>.toml` | 3 |
| `crates/shed-catalog/tests/accounts.rs` | 6 / 0 / 0 | new: as `catalog.rs` | `tests/records/` | 0 |
| `crates/shed-proto/src/events.rs` | 6 / 0 / 0 | new: `EventKind`, a variant per kind; #478, #481 and #484 are open and each adds to it | `src/events/<acp or server>/<kind>.rs`, collected; shared ≤ 110 | 1 |
| `crates/shed-proto/tests/protocol_doc/machine.rs` | 6 / 0 / 0 | `example`, 103 lines | #424: `examples/<method>.rs`; shared ≤ 150 | 4 |
| `crates/shed-server/src/registry/acp.rs` | 6 / 0 / 0 | new: `Registry::emit`, an arm per event kind, 100 lines | `registry/emit.rs`, a function per kind; the rest shared ≤ 120 | 9 |
| `docs/accounts/usage.md` | 6 / 0 / 0 | new: four topics in one page | `limits.md`, `balance.md`, `spend.md` | 0 |
| `docs/acp/provider-records.md` | 6 / 0 / 0 | new: one paragraph that lists every record key | the keys in `record-keys.md`, two topics in their own pages, the intro frozen | 0 |
| `crates/shed-server/src/drivers/stream.rs` | 5 / 0 / 0 | new: the stream driver, one concern, 464 lines; it changes when the `Driver` trait does | shared ≤ 510 | 0 |
| `crates/shed/tests/script.rs` | 5 / 0 / 0 | new: five topics in 699 lines | `tests/script/`, a file per topic, as the other test folders | 0 |
| `docs/accounts/login.md` | 5 / 0 / 0 | new: a second table of record keys, and four topics | the keys in `record-keys.md`; four topic pages | 0 |

## Statecharts

A listed file, as on 2026-11-16:

```
            its slice merges
  listed ───────────────────────┬─▶ gone      (moved or split; the new files start at zero)
                                ├─▶ frozen    (an old list or an intro: a PR that adds a line fails)
                                └─▶ shared    (under its limit)
  shared ── reaches its limit ──▶ the next feature goes in a new file; only an ADR raises a limit
  gone ──── a new file is listed again ──▶ it was cut along the wrong line: the next report says so
```

An event kind, from file to the type clients match on:

```
  src/events/<acp|server>/<kind>.rs
        │ cargo build (the folder changed, so the build script runs again)
        ▼
  read ── not `enum Kind { … }`, or no variant named as the file ──▶ build fails, naming the file
        │
        ▼
  `EventKind` and `is_acp` written to OUT_DIR (a kind under acp/ is one the bridge may emit)
        │
        ▼
  compiled in ── `just generate` ──▶ docs/shed.openrpc.json
```

The record's key list, over two slices:

```
  two hand-kept copies (provider-records.md, login.md)
        │ slice 0
        ▼
  one hand-kept table, docs/acp/record-keys.md, a row per key in name order
        │ slice 2: each row's text moves into record/<key>.md
        ▼
  generated: `just generate` writes the page from the key files; a hand edit fails local/generated
```

## Slices

| # | what | files leaving the list | was | queue marks |
|---|---|---|---|---|
| 0 | marks; `docs/accounts/` and `docs/acp/` by topic, `record-keys.md`; `shed-catalog/tests/records/`, `shed/tests/script/` | 7 | new | plain (this issue) |
| 1 | `shed-proto`: event kinds as files; the row format gate | 1 | new | `--serial` |
| 2 | `shed-proto`: `record/`, `agents/` in two files, `record-keys.md` generated | 1 | #424's 1 | `--serial` |
| 3 | `shed-catalog`: every built-in record a folder of parts | 2 | #424's 4 | plain |
| 4 | `shed-proto`: the `script:` key, `examples/` | 3 | #424's 1 | `--serial` |
| 5 | `shed-client`: `src/calls/` and its build script | 1 | #424's 3 | `--serial` |
| 6 | `shed`: account actions as files | 1 | new | plain |
| 7 | `shed-proto`: `accounts/` and `terminal/` by concern | 2 | #424's 2 | `--refactor --serial` |
| 8 | `shed-accounts`: `store/`, `check/`; `shed-server`: `accounts/`; the fixtures on defaults | 4 | #424's 5 | `--serial` |
| 9 | `shed-server`: `registry/run/`, `registry/emit.rs`, `lane/`, `drivers/acp/` | 4 | #424's 6 | `--refactor --serial` |

The order is by what each saves: 1 to 6 are lists that open PRs add to every day, and each is a small PR; 7 to 9
move about 6,500 lines between them and cost every open PR on those files one update round. Slice 0 depends on
nothing. Slices 1, 2, 4 and 7 all move `shed-proto` files, so they run one at a time, 7 last. Whichever of 4 and 8
lands first gives `Account` its `Default`; whichever of 1 and 5 lands first makes the format gate. No slice waits
for the open PRs on its files to land: there is never a week without one, and waiting is how a slice goes unbuilt.
Each move is checked with `git diff --color-moved=dimmed-zebra` and the same test names before and after.
