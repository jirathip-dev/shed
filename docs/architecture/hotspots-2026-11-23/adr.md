# ADR: hotspots week of 2026-11-23: the lists the last split left by hand (#424)

## Summary

Decision: the 24 files are hot for four reasons. Eight still hold a list that every feature adds a line to (the keys of an agent record, the client's call per API method, which methods a script may call, the example per method, and a copy of that last list in a doc): each becomes a folder with one file per entry that the build collects, as API methods and commands already are. Eight are one large file that an epic (accounts, hosts, lanes) kept editing: each is split by concern. One doc is split by topic. Six are small or one concern and stay whole under a size limit. One is already deleted.
Slices: (0) marks, the releases doc by topic, the copied list deleted: 8 files leave the list, no product code moves; (1) shed-proto's lists as files; (2) shed-proto's account and terminal types by concern; (3) the client's calls as files; (4) each built-in agent record as a folder of parts; (5) the account store, checks and server code by concern; (6) starting a run, the lane and the ACP driver by concern.
Open questions: (1) the client's calls become small files that a build step joins back into the one interface the orchestrator and cooee import, so both build unchanged (recommended); the plainer layout, one small interface per area, would change an import line in both repos: which? (2) each run option still reaches the lane's own process as its own variable; one typed value would end that but changes how saved terminals restart, so it is not in this plan: file it as its own issue?

Status: proposed (architect lane, 2026-11-29). [README.md](README.md) has the table of all 24 files and how a PR
reads afterwards; [shapes.md](shapes.md) the formats and file maps; [boundaries.md](boundaries.md) the call rules.

## Question

The plan of 2026-11-16 (#246) turned API methods, error codes, handlers, commands and tests into files. A week
later 24 other files are listed. Which of them hold a list that plan did not reach, which are one file an epic kept
editing, and which are simply small and busy? And what layout takes each one off the list without bringing the
same collisions back under a new name?

## Where it stands

Counted on staging's first-parent history since 2026-11-15 (131 commits), by the function each hunk falls in.

- **A method is still four hand-kept lines outside its own files**: an arm of `Method::in_script` in
  `shed-proto/src/script.rs`, the same fact again in a table row of `docs/architecture/script/README.md` (a test
  in `crates/shed/tests/script.rs` compares the two), an arm of its area's `example` under
  `tests/protocol_doc/`, and a function in the client's `Calls` trait. `skill/script/methods.md`, which
  `just generate` writes, already lists every method with its script class.
- **An agent record key is a field of `struct Provider`** (41 fields) and a section of `claude.toml` (159
  lines). 14 of the 16 commits on `agents.rs` added or changed a field.
- **The client's 52 calls sit in one trait** under one `use` list of over 50 names, which rustfmt reflows on every
  addition. A trait is one block: Rust cannot spread it over files.
- **Two test fixtures name every field of `Account`** (`work()` in `protocol_doc/accounts.rs`, `account()` in
  `choice.rs`), so each new fact of an account edits both. `Account` has no `Default`.
- **`Registry::run` is 103 lines** of the 105 a function may have. Every run option of the last two weeks
  (account, sandbox, judge, stale lock) added lines to it.
- **The accounts epic made five files hot at once**: `shed-proto/src/accounts.rs` (827 lines, five concerns),
  `shed-accounts/src/store.rs` (675, four), `check.rs` (434, five probes), `shed-server/src/accounts.rs` (397,
  three) and `choice.rs`. The lane work did the same to `lane.rs` (1,019) and `drivers/acp.rs` (1,122, half of
  it lane tests).
- **`ci/cap.toml` is gone**: #430 removed the repo-wide line cap and the file with it.
- **`ci.yml` is 26 lines** since gatekeeper's adoption; each gate is a file in `.gatekeeper/gates/`.
- **A file in a `[[collect]]` folder is still counted**: `shed-accounts/src/store.rs` and
  `shed-server/src/registry/run.rs` are both in one and both listed. Only `frozen`, `generated` and `shared`
  take a file off the report; a moved file starts at zero under its new path.

## Options

| | Option | Verdict |
|---|---|---|
| A | Mark all 24 `shared` under size limits, move nothing | no: the lists stay lists, and `Registry::run` cannot take one more option |
| B | Rows as files for the lists; split by concern for the epic files; `shared` under a limit for the small ones | **chosen** |
| C | Client: one small trait per area, each implemented for every `Calls` | no (open question 1): callers then import the area traits, so `use shed_client::Calls` in the orchestrator and cooee stops finding the calls |
| D | Client: leave `Calls` whole in its own file, `shared` under a limit | no: a trait cannot continue in a new file when it is full, which is what a limit asks for |
| E | Record keys: split `Provider` into nested structs by area, flattened on the wire | no: serde cannot combine a flattened struct with the refusal of unknown keys the record relies on |
| F | Examples as JSON files beside the method files | no: five account methods would each carry a copy of the same account, and a renamed field would no longer fail to compile |
| G | Run options as numbered step files collected into a pipeline, as doctor rows are | no: the steps depend on each other's results (the account before the bridge, the name before the sandbox, a spare ends the run early), so the order is the code; phases called by name from one short function say that plainly |
| H | One typed value from the server to the lane's own process instead of an argument or variable per option | not here (open question 2) |

## Decision

1. **The rule stands** (#246): a table that features add rows to is a folder with one file per row, collected by a
   build script; what two rows share lives outside the folder. A file that is one concern grown large is split by
   concern. A file that is small, or cannot be a folder, is `shared` under a limit.
2. **Record keys** (slice 1). `crates/shed-proto/record/<key>.md` holds a key's type and its line of prose.
   `shed-proto/build.rs` writes `struct Provider` from them. `agents.rs` becomes `agents/record.rs` (the record's
   own types and readers) and `agents/list.rs` (the agents list's types).
3. **The script class** (slices 0 and 1). Each method file gains a required key, `script: read`, `guarded` or
   `refused`; the build writes `Method::in_script` from it. The script README's three lists and the test that
   compares them are deleted in slice 0: the README names the generated `skill/script/methods.md` instead, and is
   frozen, as a built design's record.
4. **Examples** (slice 1). `crates/shed-proto/tests/protocol_doc/examples/<method>.rs` is one `example`
   function. The build writes the table from `Method` to it with no `_` arm. Each area's file keeps only the
   fixtures its examples share. `Account` derives `Default`, and the fixtures name only the fields they set.
5. **API types by concern** (slice 2): `shed-proto/src/accounts/` in six files, `terminal/` in four. `RunParams`
   and `TerminalInfo` keep their shape and stay busy, each in a short file of its own, `shared`.
6. **Client calls** (slice 3). `crates/shed-client/src/calls/<method>.rs` holds the typed calls over one method,
   written as they are today. A new `shed-client/build.rs` hands them to a macro in `lib.rs` that wraps them in
   `pub trait Calls`. Rows name API types as `proto::Name`, so there is no import list. The trait, its name and
   every call's signature stay as they are.
7. **Record parts** (slice 4). Every built-in record is a folder, `crates/shed-catalog/providers/<agent>/`, of
   TOML parts; a part is what one feature owns. `Catalog::built_in` joins them and refuses a key two parts set.
   The host's own `<config>/providers/<agent>.toml` stays one file.
8. **Accounts by concern** (slice 5): `shed-accounts/src/store/` in four files, `check/` a probe a file,
   `shed-server/src/accounts/` in four files.
9. **The run path by concern** (slice 6): `registry/run/` by phase, with `Registry::run` a short list of phase
   calls; `lane/` in seven more files beside its three; `drivers/acp/` with the driver in three files and its
   tests by topic.
10. **Docs by topic** (slice 0): `docs/releases/<topic>.md`, the intro in `README.md`, frozen.
11. **`shared` under a limit** (slice 0) for `ci.yml`, `release.yml`, `dispatch.rs`, `machines.rs` and
    `drivers/launch.rs`: each is one concern or one pipeline, with at most one update round in two weeks. A limit
    is the file's size today plus about a tenth. When a file is full the next feature goes in a new file.
12. **Not done.** No type, field, method, module or wire name changes. No new dependency and no new crate. `release.yml`
    is not split: its jobs share one target and need each other. The server still hands each run option to the
    lane's process as an argument or a variable (`drivers/launch.rs`).

## Consequences

- A feature that adds a record key, a method, an example or a client call adds files and edits no shared list.
  8 files leave the list with slice 0, the other 16 over slices 1 to 6.
- The record's keys come out in name order in `docs/protocol.md`, `docs/shed.openrpc.json` and
  `shed agents --json`; `just generate` rewrites the docs and the goldens once. The client's calls come out in
  name order in its rustdoc. No name or type changes, so `PROTOCOL` stays and cooee and the orchestrator build unchanged.
- `Method` loses nothing: `in_script` is written by the build instead of by hand. A new method must say its
  script class, as the `match` with no `_` arm made it today.
- `shed-client` gains a build script (about 15 lines on `build/collect.rs`). It reads only its own folder, so the
  git dependency the orchestrator and cooee have on it builds as `shed-proto`'s does today.
- A client call row is not a Rust file on its own: `cargo fmt` does not reach it and an editor shows no types in
  it. A compile error in one points into `OUT_DIR` and shows the function. A new gate, `local/rows-fmt`, runs
  `rustfmt --check` on the rows; the format rule in the repo's `rules.md` names it.
- Two PRs that add the same row conflict as before (the same new file). Two parts of one record that set the
  same key no longer conflict in git: the merged tree fails the catalog's test, naming both parts.
- The script README can no longer be edited without lifting its freeze in the same PR. A method's reason for its
  class, where it has one, is prose in its method file.
- Each open PR takes one update round per slice that moves a file it edits. `git blame` and `orch why` follow a
  moved file with `-M`, a split one with `-C`.
- The repo's `arch.toml` grows by about 140 lines; its own limit goes from 535 to 700.
- `RunParams`, `TerminalInfo`, `Account` and `Registry::run` stay places where run options and account facts
  meet, now in files of 100 to 180 lines marked `shared`. If one of the new by-concern files is listed again, it
  was cut along the wrong line and the next report says so.

Run here, outside the repo, with rustc 1.97.1 and the orchestrator at `2cbc57e`: a trait whose functions a build script reads
from a folder and passes to a `macro_rules!` wrapper compiles, its test passes, pedantic clippy lints the result,
and a type error in a row is reported with the row's function; `include!` inside a trait body is refused by rustc,
which is why the macro; `rustfmt --check` exits 1 on an unformatted row and 0 on a formatted one; the arch check
passes a PR that edits a file and freezes it in the same PR, and fails the next PR that adds a line to
it, naming the collected folder. Not run: any slice, arch-check's comment rule on a row's `///` line, and the
build time the two new tables add.

## Open questions for the owner

1. **The client's calls.** Rows joined by a build step keep `Calls` as it is, at the price of files that are not
   Rust on their own (recommended: nothing changes for the orchestrator and cooee). Or one small trait per area
   (`AccountCalls`, `TerminalCalls`, …), plain Rust in plain files: every caller then imports the areas it uses,
   in shed and, at their next client tag, in the orchestrator and cooee.
2. **The run options' way to the lane.** `drivers/launch.rs` turns each ACP run option into an argument or a
   `SHED_ACP_*` variable, and the lane's process reads them back in four files. One typed value would make a
   new option one field. It also changes the command line saved with each terminal, which a restart replays, so
   it needs its own design. File it as an issue, or leave `launch.rs` `shared` for good?

## The `arch.toml` lines

Top-level keys go before the first table: `frozen` replaces today's line, and each `shared` list is appended to
today's. Tables go below the existing ones. If a file lands over its limit, the slice's PR sets the limit to the
landed size rounded up to the next ten and says so in its body.

Slice 0. The last `[[size]]` table replaces today's limit of 535 for the repo's `arch.toml`:

```toml
frozen = ["docs/acp/README.md", "docs/architecture/script/README.md", "docs/releases/README.md"]
shared = [                                   # appended
    ".github/workflows/ci.yml",
    ".github/workflows/release.yml",
    "crates/shed-server/src/dispatch.rs",
    "crates/shed-server/src/drivers/launch.rs",
    "crates/shed-server/src/machines.rs",
]

[[collect]]
dir = "docs/releases"
glob = "[!R]*.md"

[[size]]
paths = [".github/workflows/ci.yml"]
max_file_lines = 40

[[size]]
paths = ["crates/shed-server/src/drivers/launch.rs"]
max_file_lines = 170

[[size]]
paths = [".github/workflows/release.yml"]
max_file_lines = 230

[[size]]
paths = ["crates/shed-server/src/dispatch.rs"]
max_file_lines = 480

[[size]]
paths = ["crates/shed-server/src/machines.rs"]
max_file_lines = 610

[[size]]
paths = ["arch.toml"]
max_file_lines = 700
```

Slice 1, `shed-proto`'s lists:

```toml
shared = [                                   # appended
    "crates/shed-proto/src/script.rs",
    "crates/shed-proto/tests/protocol_doc/accounts.rs",
    "crates/shed-proto/tests/protocol_doc/machine.rs",
    "crates/shed-proto/tests/protocol_doc/main.rs",
]

[[collect]]
dir = "crates/shed-proto/record"
glob = "*.md"

[[collect]]
dir = "crates/shed-proto/src/agents"
glob = "*.rs"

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

Slice 2, `shed-proto`'s types:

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
paths = ["crates/shed-proto/src/accounts/account.rs", "crates/shed-proto/src/terminal/info.rs"]
max_file_lines = 180
```

Slice 3, the client:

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

Slice 4, the catalog. The six `[[ban]]` reasons that name `crates/shed-catalog/providers/<name>.toml` are
reworded to `providers/<name>/`:

```toml
[[collect]]
dir = "crates/shed-catalog/providers"
glob = "*/*.toml"
```

Slice 5, accounts:

```toml
shared = ["crates/shed-accounts/src/choice.rs"]   # appended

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
paths = ["crates/shed-accounts/src/choice.rs"]
max_file_lines = 320
```

Slice 6, the run path:

```toml
shared = [                                   # appended
    "crates/shed-server/src/lane/mod.rs",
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
paths = ["crates/shed-server/src/registry/run/mod.rs"]
max_file_lines = 120

[[size]]
paths = ["crates/shed-server/src/lane/mod.rs"]
max_file_lines = 360
```
