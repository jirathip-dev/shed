# ADR: hotspots week of 2026-11-30: the approved plan was not built, and 11 new files (#491)

## Summary

Decision: 15 of the 26 files were decided by the plan approved on 2026-11-29 (#424). Only its first slice was built; its other six were never filed as issues, so the same files are listed again, larger. That plan stands, checked against today's code and cut into smaller slices. Of the 11 new files: event kinds and `shed account` actions become one file each, joined by the build; three test files become folders by topic; three docs are split by topic, and their two hand-kept copies of the agent record's key list become one page; the code that applies an event to a terminal gets its own file; one agent record is covered by the old plan; one driver file stays whole under a size limit.
Slices: (0) docs, tests and marks, no product code: 7 files leave the list; then the lists: (1) event kinds, (2) record keys, (3) record parts, (4) each method's script class and example, (5) client calls, (6) account actions; then the large files by concern: (7) API types, (8) accounts, (9) the run path.
Open questions: (1) slices 1 to 9 each need their own issue, as #246's had and #424's did not: file all nine now, in this order (recommended), or name the ones to drop? (2) the weekly report will list these files until their slice merges: should a report whose files this plan covers skip its architect lane?

Status: proposed (architect lane, 2026-12-04). [README.md](README.md) has the table of all 26 files and how a PR
reads afterwards; [shapes.md](shapes.md) the formats and file maps; [boundaries.md](boundaries.md) the call rules.

## Question

The report lists 26 files. 15 of them were on the report of 2026-11-23, whose plan (#424) the owner approved.
Why are they back, does that plan still fit the code, and what layout takes the 11 new files off the list?

## Where it stands

Read on staging `a10e7870`; hunks counted on its first-parent history since 2026-11-20, by the function each
falls in.

- **#424 was approved on 2026-11-29** with two answers: the client's calls are small files a build step joins,
  and the typed run option is its own issue (built as #445). Its slice 0 merged on 2026-12-01 (#450) and closed
  #424. Slices 1 to 6 have no issue and none of their folders exists (`shed-proto/record/`,
  `shed-client/src/calls/`, `providers/claude/`, `shed-accounts/src/store/`).
- **The 15 files grew**: `store.rs` 675 to 1,067 lines, `lane.rs` 1,019 to 1,312, shed-proto's `accounts.rs`
  827 to 990, `drivers/acp.rs` 1,122 to 1,222. `Provider` has 43 fields, `Calls` 55 functions.
- **Six list functions are full**: `Registry::run` and `Lane::input` are 104 lines of the 105 a function may
  have, the two `example` tables 103 and 101, `Registry::emit` and `shed account`'s `run` 100 each.
- **Nothing collided this week**: the report counts one predicted conflict and no update round over all 26
  files; the week before it counted 48 and 6. It does not say why. The files are no quieter: the 15 took 6 to 16
  merged PRs each.
- **`EventKind` is a list with three writers today**: #478, #481 and #484 are open and add 12, 29 and 17 lines
  to `events.rs`, each at the end of the same enum.
- **The record's keys are written down four times by hand**: the fields of `Provider`, a paragraph of
  `docs/acp/provider-records.md`, a table in `docs/accounts/login.md`, and asserts in three catch-all tests
  across `shed-catalog/tests/catalog.rs` and `accounts.rs`.
- **`crates/shed/tests/script.rs`** is the one test file of `shed` with several topics that is not yet a folder;
  its last feature edit was on 2026-11-23.
- **`drivers/stream.rs`** is one concern, the stream driver. Its PRs follow the `Driver` trait and the lane's
  order: a new argument to `prompt`, a new `effort`, the typed order of #445.

## Options

| | Option | Verdict |
|---|---|---|
| A | Mark all 26 `shared` under limits, move nothing | no: six list functions are full, so the next run option, event, example or account action has nowhere to go |
| B | A new plan for all 26 | no: nothing in today's code speaks against #424's layout, and a second plan is a second thing not built |
| C | #424's plan for its 15 files, the 11 new ones by the same rule, in smaller slices that each get an issue | **chosen** |
| D | Event kinds as `.md` rows with a named type per kind's fields | no: `EventKind::Exited { code }` becomes `EventKind::Exited(Exited { code })` at 85 places in shed, about 50 in cooee and about 20 in the orchestrator |
| E | `events.rs` `shared` under a limit | no: three open PRs append to the same enum; a limit stops none of them colliding |
| F | `cmd/account.rs` `shared` under a limit | no: its `run` cannot take another arm |
| G | Keep the docs' two key lists, split only the topics | no: every record-key PR would still edit both |
| H | Generate `record-keys.md` already in slice 0 | no: it needs the key files of slice 2, and slice 0 moves no product code |
| I | Slices 7 to 9 wait for a week with no open PR on their files | no: there is none (114 merged PRs in 14 days); #424 said to wait |

## Decision

1. **The rule stands** (#246, #424): a list that features add to is a folder with one file per entry, collected
   by a build script; a file that is one concern grown large is split by concern; a file that is small and one
   concern is `shared` under a limit. Decisions 2 to 9 of #424's ADR stand as written; [shapes.md](shapes.md)
   names what today's code adds to its file maps.
2. **Event kinds** (slice 1). `crates/shed-proto/src/events/acp/<kind>.rs` and `events/server/<kind>.rs` each
   hold one variant, written as it stands today inside `enum Kind { … }` so the file is Rust that `rustfmt`
   reads. `shed-proto/build.rs` joins them into `EventKind` and writes `is_acp` from the folder a kind is in.
   `Event`'s doc stops listing the kinds. Clients match on `EventKind` exactly as today.
3. **Account actions** (slice 6). `crates/shed/src/cmd/account/<action>.rs` holds an action's `Args` and `run`,
   as a command's file does. `crates/shed/build.rs` writes `Action` and its dispatch with the code that writes
   `Command`. What two actions share (the table) moves to `crates/shed/src/account.rs`.
4. **What an event does to its terminal** (slice 9). `registry/emit.rs` holds `Registry::emit` as a short list
   of steps, one function per event kind that changes the terminal's info, and what follows (timings, spend,
   quota) as a value handled after the event is out. `registry/acp.rs` keeps `model`, `set` and `use_account`.
5. **Catalog tests** (slice 0). `crates/shed-catalog/tests/records/` is one test binary: `main.rs` with the
   shared helpers, and a file per record key or topic. The three catch-all tests are cut by key.
6. **Script tests** (slice 0). `crates/shed/tests/script/` with `main.rs` and a file per topic, the layout of
   `tests/acp/`, `tests/cli/` and `tests/server/`.
7. **Docs** (slice 0). `usage.md` and `login.md` are split by topic and cease to exist. `provider-records.md`
   keeps only what a record is and how its three layers stack, and is frozen. The two key lists become one
   table, `docs/acp/record-keys.md`, a row per key in name order; slice 2 makes it a generated file.
8. **`shared` under a limit** (slice 0) for `drivers/stream.rs`: its size today plus a tenth.
9. **Slices are sized to be built.** Ten instead of seven; the six lists first, each a small PR; the three
   moves last. A slice does not wait for open PRs on its files.
10. **Not done.** No type, field, method, variant, module or wire name changes. No new dependency and no new
    crate. The other command groups (`machine`, `agents`, `secret`, `proxy`, `flow`, `code`) keep their one file:
    none is listed. `docs/commands/account.md` stays one page.

## Consequences

- An event kind, an account action, a record key's test and a record key's doc line are files; adding one edits
  no shared list. 7 files leave the list with slice 0, the other 19 over slices 1 to 9.
- `EventKind`'s variants come out in a new order (server kinds, then ACP kinds, each by name) in
  `docs/shed.openrpc.json`; `just generate` rewrites it once. No name or shape changes, so `PROTOCOL` stays and
  cooee and the orchestrator build unchanged.
- `shed account --help` lists the actions by name instead of in the order they were written; the help goldens
  are regenerated once.
- An event row and (slice 5) a client call row are not modules: `cargo fmt` does not reach them, and a compile
  error in one points into `OUT_DIR`. The gate `local/rows-fmt` runs `rustfmt --check` on them; the format rule
  in the repo's `rules.md` names it.
- Between slice 0 and slice 2, `record-keys.md` is one hand-kept table instead of two lists. If slice 2 is never
  built it stays that: still better than today.
- Links to `usage.md` and `login.md` are rewritten in the same PR (`choice.md`, one comment in `claude.toml`, two
  unreleased changelog entries); the repo's `rules.md` line on probes names
  `crates/shed-catalog/tests/records/probe.rs`.
- Each open PR takes one update round per slice that moves a file it edits. Slices 7 to 9 are where that costs:
  #478, #481 and #484 all edit `lane.rs` and `drivers/acp.rs` today.
- The repo's `arch.toml` grows by about 150 lines over the ten slices; its own limit goes from 700 to 760.
- `RunParams`, `TerminalInfo`, `Account`, `Reading` and the short `Registry::run` and `Registry::emit` stay
  places where features meet, each in a short file. If one of the new files is listed again it was cut along the
  wrong line and the next report says so.

Run here, outside the repo, with rustc 1.100.1 and the orchestrator at `591df23`: five event rows of all three variant shapes
(unit, tuple, fields), joined by stripping each file's first and last line, compile under `-D warnings` into one
enum whose `is_acp` matches every shape with `Self::Name { .. }`, and the test of it passes; pedantic clippy has
nothing to say about those patterns; `rustfmt --check` exits 0 on a formatted row and 1 on an unformatted one.
The arch check with slice 0's lines added passes on today's tree (2,465 files, 0 violations); with all ten
slices' lines (724 lines) it reports only the seven files slices 1, 4, 5, 6 and 9 are to shrink. Not run: any
slice, clap's name for the `use_` row, arch-check's comment rule on a client call row, and the build time the new
tables add.

## Open questions for the owner

1. **Issues for slices 1 to 9.** #246's slices were filed as #248 to #252 and all were built; #424's were not
   filed and none was. File all nine now with the marks in [README.md](README.md#slices) (recommended), or name
   the ones not worth building: 7 to 9 are the costly ones, and this week's report counts no update round on
   their files.
2. **The weekly report.** Until a slice merges, each Monday's report lists its files again and starts an
   architect lane that can only repeat this plan. Should the report skip files an approved plan covers, or the
   lane be skipped when every listed file is covered? That is the orchestrator's to change, not this repo's.

## The `arch.toml` lines

Top-level keys go before the first table: `frozen` replaces today's line, and each `shared` or `generated` list
is appended to today's. Tables go below the existing ones. If a file lands over its limit, the slice's PR sets
the limit to the landed size rounded up to the next ten and says so in its body. The existing `[[collect]]`
tables for `docs/accounts`, `docs/acp`, `crates/shed/tests` and `crates/shed-server/src/registry`, and the
`shared` mark on `crates/shed/tests/*/main.rs`, already cover the new pages, `tests/script/` and
`registry/emit.rs`.

Slice 0. The last `[[size]]` table replaces today's limit of 700 for the repo's `arch.toml`:

```toml
frozen = [
    "docs/acp/README.md",
    "docs/acp/provider-records.md",
    "docs/architecture/script/README.md",
    "docs/releases/README.md",
]
shared = [                                   # appended
    "crates/shed-catalog/tests/records/main.rs",
    "crates/shed-server/src/drivers/stream.rs",
]

[[collect]]
dir = "crates/shed-catalog/tests/records"
glob = "*.rs"

[[size]]
paths = ["crates/shed-catalog/tests/records/main.rs"]
max_file_lines = 60

[[size]]
paths = ["crates/shed-server/src/drivers/stream.rs"]
max_file_lines = 510

[[size]]
paths = ["arch.toml"]
max_file_lines = 760
```

Slice 1, event kinds:

```toml
shared = ["crates/shed-proto/src/events.rs"]   # appended

[[collect]]
dir = "crates/shed-proto/src/events"
glob = "*/*.rs"

[[size]]
paths = ["crates/shed-proto/src/events.rs"]
max_file_lines = 110
```

Slice 2, record keys:

```toml
generated = ["docs/acp/record-keys.md"]      # appended

[[collect]]
dir = "crates/shed-proto/record"
glob = "*.md"

[[collect]]
dir = "crates/shed-proto/src/agents"
glob = "*.rs"
```

Slice 3, record parts. The six `[[ban]]` reasons that name `crates/shed-catalog/providers/<name>.toml` are
reworded to `providers/<name>/`:

```toml
[[collect]]
dir = "crates/shed-catalog/providers"
glob = "*/*.toml"
```

Slice 4, the methods' lists:

```toml
shared = [                                   # appended
    "crates/shed-proto/src/script.rs",
    "crates/shed-proto/tests/protocol_doc/accounts.rs",
    "crates/shed-proto/tests/protocol_doc/machine.rs",
    "crates/shed-proto/tests/protocol_doc/main.rs",
]

[[collect]]
dir = "crates/shed-proto/tests/protocol_doc/examples"
glob = "*.rs"

[[size]]
paths = ["crates/shed-proto/tests/protocol_doc/accounts.rs"]
max_file_lines = 80

[[size]]
paths = ["crates/shed-proto/tests/protocol_doc/machine.rs"]
max_file_lines = 150

[[size]]
paths = ["crates/shed-proto/src/script.rs"]
max_file_lines = 160

[[size]]
paths = ["crates/shed-proto/tests/protocol_doc/main.rs"]
max_file_lines = 290

[[ban]]
pattern = "super::"
paths = ["crates/shed-proto/tests/protocol_doc/examples/**"]
except = []
reason = "an example shares a fixture through its area's file, never through another example"
```

Slice 5, the client:

```toml
shared = ["crates/shed-client/src/lib.rs"]   # appended

[[collect]]
dir = "crates/shed-client/src/calls"
glob = "*.rs"

[[size]]
paths = ["crates/shed-client/src/lib.rs"]
max_file_lines = 110

[[ban]]
pattern = "conn::"
paths = ["crates/shed-client/src/calls/**"]
except = []
reason = "a typed call goes through call_raw, so it works over every transport"
```

Slice 6, account actions. The `super::` and `cmd::` bans on `crates/shed/src/cmd/**` already cover the rows:

```toml
shared = ["crates/shed/src/cmd/account.rs"]  # appended

[[collect]]
dir = "crates/shed/src/cmd/account"
glob = "*.rs"

[[size]]
paths = ["crates/shed/src/cmd/account.rs"]
max_file_lines = 30
```

Slice 7, `shed-proto`'s types:

```toml
shared = [                                   # appended
    "crates/shed-proto/src/accounts/account.rs",
    "crates/shed-proto/src/terminal/info.rs",
    "crates/shed-proto/src/terminal/run.rs",
]

[[collect]]
dir = "crates/shed-proto/src/accounts"
glob = "*.rs"

[[collect]]
dir = "crates/shed-proto/src/terminal"
glob = "*.rs"

[[size]]
paths = ["crates/shed-proto/src/terminal/run.rs"]
max_file_lines = 150

[[size]]
paths = ["crates/shed-proto/src/terminal/info.rs"]
max_file_lines = 200

[[size]]
paths = ["crates/shed-proto/src/accounts/account.rs"]
max_file_lines = 250
```

Slice 8, accounts:

```toml
shared = [                                   # appended
    "crates/shed-accounts/src/choice.rs",
    "crates/shed-accounts/src/store/reading.rs",
]

[[collect]]
dir = "crates/shed-accounts/src/store"
glob = "*.rs"

[[collect]]
dir = "crates/shed-accounts/src/check"
glob = "*.rs"

[[collect]]
dir = "crates/shed-server/src/accounts"
glob = "*.rs"

[[size]]
paths = ["crates/shed-accounts/src/store/reading.rs"]
max_file_lines = 200

[[size]]
paths = ["crates/shed-accounts/src/choice.rs"]
max_file_lines = 320
```

Slice 9, the run path:

```toml
shared = [                                   # appended
    "crates/shed-server/src/lane/mod.rs",
    "crates/shed-server/src/registry/acp.rs",
    "crates/shed-server/src/registry/run/mod.rs",
]

[[collect]]
dir = "crates/shed-server/src/registry/run"
glob = "*.rs"

[[collect]]
dir = "crates/shed-server/src/lane"
glob = "*.rs"

[[collect]]
dir = "crates/shed-server/src/drivers/acp"
glob = "**/*.rs"

[[size]]
paths = ["crates/shed-server/src/registry/acp.rs", "crates/shed-server/src/registry/run/mod.rs"]
max_file_lines = 120

[[size]]
paths = ["crates/shed-server/src/lane/mod.rs"]
max_file_lines = 360
```
