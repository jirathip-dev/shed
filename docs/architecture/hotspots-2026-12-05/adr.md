# ADR: hotspots, second report of the week of 2026-11-30: 10 files in open PRs, 7 new (#646)

## Summary

Decision: 10 of the 17 files are already being converted: the last four slices of the plan approved on #491 are open PRs (#629, #631, #632, #636), and this report was filed the day that plan's first six slices merged. Nothing new is decided for them. Of the 7 new files, one is a catch-all for the machine's API types and is split by concern; two hold a start-up function that is full (the server's start-up, and the loading of saved terminals), and each is cut into named steps so the next feature has a place to go; four hold no list, were touched by five small PRs each, and stay whole under a size limit.
Slices: one, built on this issue: the marks for all 7 files, the API types as a folder, the two functions cut into steps. No behaviour, wire name or test changes.
Open questions: (1) asked on #491 and still open: should the report leave out a file that an open PR of an approved plan already converts? This lane was started for 10 such files, and will be again next Monday if any of the four PRs is still open.

Status: proposed (architect lane, 2026-12-05). [README.md](README.md) has the table of all 17 files, how a PR
reads afterwards and the statecharts; [shapes.md](shapes.md) the file maps, signatures and call rules.

## Question

The report lists 17 files one day after the plan for the last report (#491) was approved. Which of them does
that plan already cover, is it being built this time, and what layout takes the rest off the list?

## Where it stands

Read on staging `a72b30fc`; each file's history read hunk by hunk since 2026-11-21.

- **#491's plan is being built.** Its slices were filed as #618 to #626. Slices 0, 1, 3, 6, 7 and 8 merged on
  2026-12-05; 17 of its 26 files have left the list.
- **10 of today's 17 files are in the four slices still open.** Each branch was read against staging:

  | slice | issue, PR | state today | its files on today's list |
  |---|---|---|---|
  | 2 | #619, #629 | fix round, CI red | `shed-proto/src/agents.rs` (the branch deletes it) |
  | 4 | #621, #631 | fix round, CI red | `shed-proto/src/script.rs`, `protocol_doc/accounts.rs`, `machine.rs`, `main.rs` (shrunk and marked) |
  | 5 | #622, #632 | CI green, waits its merge | `shed-client/src/lib.rs` (378 lines to 77, marked) |
  | 9 | #626, #636 | review, CI red | `lane.rs`, `drivers/acp.rs`, `registry/run.rs` (deleted), `registry/acp.rs` (336 lines to 91, marked) |

  The gate logs of the reds show a failing test, the docs gate and two baseline gates on #631 and #636, and a
  check that did not start (exit 127) on #629. The review verdicts were not read. None of the four branches
  edits any of the 7 new files, except one line that #629 adds to `.gatekeeper/config.toml`.
- **The 7 new files sit at the threshold**: 5 to 7 PRs each where 5 lists a file, and no predicted conflict or
  update round on any of them.
- **Two of them hold a full function.** `listen` in `serve.rs` is 96 lines of the 105 a function may have and
  is the list of what the server starts: #291, #288, #354, #377 and #606 each added a service to it.
  `Registry::load` is 103 lines and spells out every field of `Registry` and of `Saver`; #602 added a field
  and had to edit it.
- **`shed-proto/src/machine.rs` is five areas in 274 lines**: exec, files, health, links, and since #602 the
  doctor checks, which were put there for want of a better file. Its PRs add a field to `Link` or to `Sample`.
- **Four hold no list.** `shed-server/src/events.rs` is the event log (235 lines of code, 290 of tests);
  `registry/io.rs` is read, send, keys and resize; `tests/machines/faults.rs` is one test topic of fifteen in
  its folder; `.gatekeeper/config.toml` is the gate runner's one config file, 37 lines, whose gates are already
  a file each in `.gatekeeper/gates/`. Their PRs changed different functions for unrelated features, several by
  one line.

## Options

| | Option | Verdict |
|---|---|---|
| A | Decide the 10 covered files again | no: the open branches convert them as approved; a second plan is a second thing not built |
| B | Mark all 7 new files `shared` under limits, cut nothing | no: two functions are full, so the next service, registry field or saved field has nowhere to go; and `machine.rs` would take the next area too |
| C | By what each file is: a catch-all split by concern, a full function cut into steps, the rest `shared` | **chosen** |
| D | Services as files the build collects (`services/<name>.rs`), as handlers are | no: there are seven, their start order matters (accounts are noted before their beat starts; the proxy needs the links' watch channel), their signatures differ, and one failure is fatal where another is only printed. A list in name order would be wrong; an order key in each file is the same list again |
| E | One value for what the CLI hands `serve` (paths, sample period, restart, doctor) | no: one PR in the window threaded an argument through; not this issue's |
| F | Split `faults.rs` by kind of fault | no: a link PR changes its helpers and several tests at once (#607 changed nine of its functions); a split turns one edited file into four |
| G | Split `events.rs` (log, subscriber, redaction), or move its tests out | no: one concern; its history shows no line a cut would follow |
| H | Split `.gatekeeper/config.toml` by area | no: gatekeeper reads one config file, and `.gatekeeper/run` reads the pin from it; a split is gatekeeper's to offer |
| I | Leave the 7 unmarked and see whether they return | no: they start another architect lane next Monday, and the two functions are full either way |

## Decision

1. **The 10 covered files are not decided again.** They leave the list when #629, #631, #632 and #636 merge.
   The rule of #246, #424 and #491 stands: a list is a folder, a file of several concerns is split by concern,
   a small file of one concern is `shared` under a limit.
2. **`crates/shed-proto/src/machine/`**: `exec.rs`, `stats.rs`, `link.rs`, `doctor.rs` and a `mod.rs` that
   re-exports them, as `accounts/` and `terminal/` are since slice 7. Each type moves whole. `link.rs` and
   `stats.rs` are `shared` under a limit: `Link` and `Sample` are where link facts and health measures meet.
3. **`serve.rs`: `listen` is five steps**: `load`, `start`, `open`, `serving`, `drain`, private functions in
   the same file, called in that order. A new background service is one statement in `start`; something the
   CLI hands the registry is one line in `load`. The file is `shared` under a limit.
4. **`registry/load.rs`: `Registry::load` is a short list of steps.** One saved terminal becomes its entry in
   `Revive::entry`; the fields' start values move to `Registry::new` in `registry/mod.rs`, beside the struct,
   and `Saver` gets a `Default`. A new field no longer opens `load.rs`. The file is `shared` under a limit.
5. **`shared` under a limit, nothing moved**, for `shed-server/src/events.rs`, `registry/io.rs`,
   `tests/machines/faults.rs` and `.gatekeeper/config.toml`: each at its size today plus about a tenth.
6. **One slice, on this issue**, queued `--refactor`: it edits, moves and adds no test.
7. **Not done.** No type, field, method, variant, module path or wire name changes. No new dependency, crate or
   build step. `watch`, `kill`, `sample` and `record_stats` stay in `serve.rs`. The redaction helper stays in
   `events.rs`.

## Consequences

- 7 files leave the list when this slice merges, 10 when the four open PRs do.
- `docs/shed.openrpc.json` and `docs/protocol.md` do not change: the types keep their names and text.
  `just generate` writing a difference means the move changed something, and the PR is wrong. `PROTOCOL` stays;
  the orchestrator and cooee build unchanged.
- A feature that adds a registry field edits `registry/mod.rs` (shared ≤ 350, 243 lines today, about 25 more
  after this) and no longer `load.rs`.
- `link.rs` at 100 lines has room for about eight more link facts, `stats.rs` for about ten more measures. At
  the limit the next ADR decides whether a link's facts become two structs. The four whole files send their
  next feature to a new file when they reach theirs.
- An open PR that edits `shed-proto/src/machine.rs` takes one update round. Today none does: the branches of
  #638 and #640 touch none of this slice's files, and #645 has no branch yet.
- The repo's `arch.toml` is 646 lines; the four open slices add 77 and this one 44. Its own limit goes from 760
  to 820.
- If `serve.rs` or `load.rs` lands over its limit, the PR sets the limit to the landed size rounded up to the
  next ten and says so in its body, as #491's slices did.

Run here: the arch check with `--config <today's arch.toml plus the lines below>` on today's tree; see
[the result](#check). Not run: the slice itself.

## Open questions for the owner

1. **The weekly report** (question 2 of #491's ADR; this lane found no answer to it). A report filed while slices of an
   approved plan are open lists their files again and starts an architect lane that can only repeat the plan:
   10 of 17 files today. Should the report leave out a file that an open PR deletes or marks in
   the repo's `arch.toml`, or the lane be skipped when every listed file is such a file? That is the orchestrator's to
   change, not this repo's. Until then, each such report costs one architect lane.

## The `arch.toml` lines

Top-level keys go before the first table: the `shared` list is appended to today's. Tables go below the
existing ones. The last `[[size]]` table replaces today's limit of 760 for the repo's `arch.toml`. The existing
`[[collect]]` tables for `crates/shed-server/src/registry` and `crates/shed/tests` already cover `load.rs`,
`io.rs` and `faults.rs`.

```toml
shared = [                                   # appended
    ".gatekeeper/config.toml",
    "crates/shed-proto/src/machine/link.rs",
    "crates/shed-proto/src/machine/stats.rs",
    "crates/shed-server/src/events.rs",
    "crates/shed-server/src/registry/io.rs",
    "crates/shed-server/src/registry/load.rs",
    "crates/shed-server/src/serve.rs",
    "crates/shed/tests/machines/faults.rs",
]

[[collect]]
dir = "crates/shed-proto/src/machine"
glob = "*.rs"

[[size]]
paths = [".gatekeeper/config.toml"]
max_file_lines = 60

[[size]]
paths = ["crates/shed-proto/src/machine/link.rs"]
max_file_lines = 100

[[size]]
paths = ["crates/shed-proto/src/machine/stats.rs"]
max_file_lines = 160

[[size]]
paths = ["crates/shed-server/src/registry/io.rs"]
max_file_lines = 220

[[size]]
paths = ["crates/shed/tests/machines/faults.rs"]
max_file_lines = 340

[[size]]
paths = ["crates/shed-server/src/serve.rs"]
max_file_lines = 380

[[size]]
paths = ["crates/shed-server/src/registry/load.rs"]
max_file_lines = 420

[[size]]
paths = ["crates/shed-server/src/events.rs"]
max_file_lines = 580

[[size]]
paths = ["arch.toml"]
max_file_lines = 820
```

## Check

The arch check with `--config <file>` on staging `a72b30fc`, the file being today's `arch.toml` with the
`shared` entries, the `[[collect]]` table and the `[[size]]` tables above added: `arch-check: 2644 files, 0
violations`, exit 0. That run had four limits tighter than the ones above (`link.rs` 80, `stats.rs` 140,
`serve.rs` 360, `load.rs` 400) and the repo's `arch.toml`'s own at 860 on a file of 691 lines; it was not run again
with the final numbers, since a looser limit adds no violation and the run regenerates every golden (12 minutes
of builds). So on today's tree every file to be marked is under its limit, a `shared` file may also sit in a
collected folder, and a `[[collect]]` on a folder that does not exist yet is not a violation.

Not run: the slice itself, and so not shown: that `just generate` writes no difference after the move of
`machine.rs`, and that `serve.rs` and `load.rs` land under 380 and 420 lines.
