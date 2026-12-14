# Hotspots, week of 2026-12-14: the crate list is cargo's, ACP types a file per method (#745)

## Summary

Decision: Three of the four files are hot for one reason: the list of crates shed publishes is copied by hand into the publish script, the package gate and the crates.io page, so each new crate edited all three (17 of their 23 commits). The script now asks the workspace for its crates and lets cargo order them, the gate stops checking a list that no longer exists, and the page stops naming and counting crates. The fourth, the ACP protocol types, becomes a folder with one file per method, like the machine and terminal types next to it.
Slices: two, independent: (1) the release trio, on this issue; (2) the ACP types folder, a pure move.
Open questions: none.

Status: proposed (architect lane, 2026-12-14), read on staging `199ae283`. The decision and the `arch.toml`
lines: [adr.md](adr.md). The shapes, the file map and who calls whom: [shapes.md](shapes.md).

## Why each file is on the list

Every commit since 2026-11-30 (`git log`; the report counts 5 or 6 merged PRs, its window by merge time), by
what it changed:

| file | commits | for the crate list | for anything else |
|---|---|---|---|
| `.gatekeeper/gates/package.toml` | 7 | 7: #644, #674, #685, #686, #688, #692, #717 (the `-p` lists, then the order check and the count in `about`) | none |
| `scripts/crates-publish.sh` | 7 | 5: #644, #674, #688, #692, #717 (the `crates=` line) | 2: #690 the token error, #657 the URL |
| `docs/releases/crates.md` | 9 | 5: #644, #674, #688, #692, #717 (the table, "the 12", "the 13") | 4: #690 error text, #696 owner-step status, #735 runner, #666 docs rewrite |
| `crates/shed-proto/src/acp.rs` | 7 | n/a | 7 features: method params appended (#500, #501, #685, #687), session fields (#462, #610, #687, #717) |

The crate list lives in four places today: the script's `crates=` line (by hand, in dependency order), the
gate's check that the script lists every member in that order, the doc's table and its counts, and the
`.gitlab-ci.yml` comment's count. cargo 1.97 (the toolchain) already knows both facts: the members are
`crates/*`, and `cargo publish -p a -p b …` publishes the selected crates in dependency order. Checked on this
branch with `cargo publish --dry-run --no-verify --locked -p shed-client -p shed-proto -p shed-tools`: it packaged
and uploaded shed-tools, shed-proto, shed-client, in that order, from the reversed arguments.

`acp.rs` is 408 lines of 13 types for six methods and the session they report on. It is not a list; it is a
layer file for a busy domain. Its siblings `machine/`, `terminal/`, `accounts/` and `agents/` were split into a
file per method or area for the same reason and are already `[[collect]]` folders.

## How it reads afterwards

**A PR that adds a crate** (say `shed-foo`) adds `crates/shed-foo/` with `version.workspace = true` and its
`[workspace.dependencies]` entry with a `version`. It touches none of the three release files. The package gate's
`cargo publish --dry-run --workspace` proves it packages; the next tag's job publishes it after its dependencies.
The one owner step (publish a new crate once by hand, then add its trusted publisher) is in `crates.md` already,
as a procedure that names no crate.

**A PR that adds `acp.foo`** adds `crates/shed-proto/src/acp/foo.rs` with `FooParams` (and its result type, if
any), and two lines in `acp/mod.rs`: `mod foo;` and `pub use foo::*;`. Two such PRs add different files; their
`mod.rs` lines sit in alphabetical order, apart unless the names are neighbours.

**A PR that adds a session field** edits `acp/session.rs` (or `acp/capabilities.rs` for a flag). That file is the
one place a session's wire shape lives; it is `shared` under a size cap, as `terminal/info.rs` is.

**Callers** do not change: `shed_proto::lib.rs` keeps `pub mod acp; pub use acp::*;`, and `acp/mod.rs` re-exports
every file, so `shed_proto::AcpSession` and `shed_proto::acp::SetParams` both still resolve.

## Statechart

None: no state is added or changed. The publish job's skip-if-published loop keeps its behaviour (a re-run
publishes nothing twice); see [shapes.md](shapes.md) for its order of steps.
