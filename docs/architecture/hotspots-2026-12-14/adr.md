# ADR: hotspots week of 2026-12-14: the crate list is cargo's, ACP types a file per method (#745)

## Summary

Decision: The publish script stops carrying a hand-kept list of crates: it reads the workspace's crates and hands the unpublished ones to cargo in one call, which orders them by dependency itself. The package gate drops its check of that list, and the crates.io page drops its crate table and counts. The ACP protocol types move from one file into a folder, one file per method plus the session's own files.
Slices: two, independent: (1) the release trio: script, gate, page, and the CI comment's count; (2) the ACP types folder, a move with no wire or API change.
Open questions: none.

Status: proposed (architect lane, 2026-12-14), read on staging `199ae283`. Counts and how a PR reads
afterwards: [README.md](README.md). The shapes, file map and call rules: [shapes.md](shapes.md).

## Question

The report lists `crates/shed-proto/src/acp.rs` (6), `docs/releases/crates.md` (6),
`.gatekeeper/gates/package.toml` (5) and `scripts/crates-publish.sh` (5). What makes PRs edit each one, and what
layout stops them sharing it?

## Options

| | Option | Verdict |
|---|---|---|
| A | Leave the release trio; crates stop being added | no: #717 added shed-tools a week after "all 12"; a new crate edits three files and a CI comment |
| B | Move the crate list to one data file (`release/crates.txt`) the script, gate and doc read | no: still a hand-kept list in dependency order, and still a check that it is complete; cargo knows both facts |
| C | `cargo publish --workspace` in the script | no: it refuses a version already on crates.io, so a re-run after a half-published tag fails; the skip loop stays |
| D | The script reads the members from `crates/*/Cargo.toml`, skips each version crates.io has, and passes the rest as `-p` to one `cargo publish`; cargo orders them | **chosen** for the script |
| E | Generate the doc's crate table from `cargo tree` | no: a table nobody needs once publishing is automatic; `cargo tree -p <crate> --depth 1` answers it |
| F | Drop the table and the counts from `crates.md`; keep the procedure | **chosen** for the page |
| G | Mark the three release files `shared` | no: hides them while the cause stays; each is already one file per area (`docs/releases/`, `.gatekeeper/gates/` are collected folders) |
| H | `acp.rs` `shared` under a size cap | no: method params are entries of a list; a file per method is how `machine/` and `terminal/` already work |
| I | `acp/` a folder, one file per method, the session in its own files | **chosen** for the ACP types |
| J | Group `AcpSession`'s fields into sub-structs with `#[serde(flatten)]` | no: a wire-neutral refactor nobody asked for; the session is one shape and stays one file |

## Decision

1. **`scripts/crates-publish.sh` holds no crate names.** It lists the workspace members from
   `crates/*/Cargo.toml` (each manifest's first `name =`, the `[package]` name), skips each whose version
   crates.io serves, logs in once if any is left, and runs one `cargo publish --locked -p <each>`. cargo 1.97
   publishes them in dependency order and waits for each to be served before the next. Script contract:
   [shapes.md](shapes.md).
2. **The package gate drops the list check** (the `crates=` sed, the count compare and the order loop). Its
   `cargo package --workspace` and `cargo publish --dry-run --workspace` stay; the dry run already proves cargo
   can order and package every member. Its `about` and `fix` lose the count, the issue list and the order clause.
3. **`docs/releases/crates.md` names and counts no crate.** The table goes; "the 13", "all 12", "the first 12
   published by hand at 0.2.1" go; the owner steps stay as a procedure (a new crate: publish once by hand, add
   its trusted publisher, turn off token publishing after its first job). The `package` gate paragraph says it
   proves every member packages and publishes in order. The `.gitlab-ci.yml` comment's "the 13 shed crates"
   becomes "every workspace crate".
4. **`crates/shed-proto/src/acp.rs` becomes `crates/shed-proto/src/acp/`**, a `[[collect]]` folder: a file per
   method's types, `session.rs` and `capabilities.rs` for the session's shape, `mod.rs` only `mod` and
   `pub use` lines. Every type keeps its name, derives, `///` line and wire shape; `lib.rs` is not edited.
   `docs/protocol.md` and `docs/shed.openrpc.json` regenerate byte for byte. File map: [shapes.md](shapes.md).
5. **`acp/mod.rs` and `acp/session.rs` are `shared`** under size caps (40 and 140 lines), as
   `terminal/mod.rs` and `terminal/info.rs` are: mod lines and session fields are where features meet.
6. **Two slices**, either order, no playbook mark on (1); (2) is a pure move and fits `--refactor`.
7. **Not done.** No change to the publish job's runner, token exchange or skip rule. No new test for the
   script: `scripts/crates-publish-test.sh` already runs it (its stubbed `cargo pkgid` answers per crate) and
   must still pass. No change to `scripts/crates-publish-test.sh` unless its stub breaks. No other proto file.

## Consequences

- A new crate touches none of the release files. Its one manual step (the first publish by hand, then its
  trusted publisher) is on the owner, as today.
- A workspace member that must never be published would need `publish = false`; the script then has to skip
  it. None exists today; the slice adds that skip only when one does.
- The publish log reads differently: one `Packaging`/`Uploading` block from cargo after the skip lines, and no
  `<crate> <v> published` line per crate. The skip lines stay.
- A half-published tag re-run still publishes only what is missing, in order.
- The three release files' counts restart at this issue's approval (hotspots count only after the last ruling);
  they are not marked, so a new cause would list them again.
- An `acp.*` method PR adds one file and two `mod.rs` lines. Session-field PRs still share `session.rs`, by
  design: that is the wire shape, and the cap keeps it from absorbing method types again.
- `.drover/arch.toml` goes from 802 to 816 lines, under its own cap of 820.

## The `arch.toml` lines

For slice (2), in the PR that splits the file. Append to the top-level `shared` list; the tables go below the
existing ones. Slice (1) adds none.

```toml
shared = [                                   # appended
    "crates/shed-proto/src/acp/mod.rs",
    "crates/shed-proto/src/acp/session.rs",
]

[[collect]]
dir = "crates/shed-proto/src/acp"
glob = "*.rs"

[[size]]
paths = ["crates/shed-proto/src/acp/mod.rs"]
max_file_lines = 40

[[size]]
paths = ["crates/shed-proto/src/acp/session.rs"]
max_file_lines = 140
```

No `frozen` line: the old `acp.rs` is deleted, and a Rust module root cannot be a glob, so `mod.rs` takes its
`mod` lines under the cap, as `machine/mod.rs` and `terminal/mod.rs` do.

## Check

Run on this branch (staging `199ae283` plus this folder and its regenerated index line):

| run | result |
|---|---|
| `drover arch-check`, today's `arch.toml` | `arch-check: 2931 files, 0 violations` |
| the same with the lines above (816 lines) | `arch-check: 2931 files, 0 violations` |
| `cargo publish --dry-run --no-verify --locked -p shed-client -p shed-proto -p shed-tools` | packaged and uploaded shed-tools, shed-proto, shed-client, in that order |
| the members `awk` of [shapes.md](shapes.md) | 13 names, `shed-cli` for `crates/shed` |

Not run: either slice, the package gate and `scripts/crates-publish-test.sh` against the new script.
