# Shapes and boundaries (#745)

## The publish script's contract

Input: the checkout at the tag, `CRATES_IO_ID_TOKEN` (or `CARGO_REGISTRY_TOKEN`). Output: each workspace crate
at its version on crates.io. The steps, in order (a sketch of how it reads; the token functions are today's):

```sh
members=$(awk -F'"' '/^name = /{print $2; nextfile}' crates/*/Cargo.toml)
todo=
for crate in $members; do
  v=$(version "$crate")
  if on_crates_io "$crate" "$v"; then
    echo "$crate $v is on crates.io already: skipped"
  else
    todo="$todo -p $crate"
  fi
done
[ -n "$todo" ] || { echo "every crate is on crates.io already"; exit 0; }
login
cargo publish --locked $todo
```

| step | fails when | effect |
|---|---|---|
| members | no manifest | exit 1, nothing published |
| `on_crates_io` | crates.io answers neither 200 nor 404 | exit 1 before any login |
| `login` | the exchange is refused | exit 1, the status and crates.io's body printed, never the JWT (#690, kept) |
| `cargo publish` | a crate fails to build or upload | cargo stops there; the ones before it stay published; a re-run skips them |

Order of the publish job, one run:

```mermaid
stateDiagram-v2
  [*] --> Listing
  Listing --> Asking: members read
  Asking --> Asking: next crate (skip or add -p)
  Asking --> Done: nothing left
  Asking --> LoggingIn: some left
  LoggingIn --> Publishing: token
  LoggingIn --> Failed: refused
  Publishing --> Done: cargo exit 0
  Publishing --> Failed: cargo exit != 0
  Done --> [*]
  Failed --> [*]: re-run resumes at Asking
```

`members` reads `crates/*`, the workspace's own `members` glob. The `[package]` table is each manifest's first
`name =` line today (checked: 13 names, `shed-cli` for `crates/shed`, not its `[[bin]]` name).

## The package gate's `run`, after

```sh
set -eu
rm -rf "${CARGO_HOME:-$HOME/.cargo}"/registry/src/*/shed-*-[0-9]*
key=$(find crates Cargo.toml Cargo.lock -type f | sort | xargs cksum | cksum | cut -d' ' -f1)
dir=${CARGO_TARGET_DIR:-target}/package-$key
trap 'rm -rf "${dir:?}"' EXIT
cargo package --locked --target-dir "$dir" --workspace
cargo publish --dry-run --locked --no-verify --target-dir "$dir" --workspace
```

`about`: every workspace crate packages and builds from its tarball alone, and `cargo publish --dry-run
--workspace` orders and passes them all. `fix`: keep every file a crate builds from inside its folder (a symlink
to a shared file is fine) and give a path dependency between them a version. `paths` unchanged.

## The ACP types folder

`crates/shed-proto/src/acp.rs` (408 lines) becomes, type for type:

| file | types | today's lines |
|---|---|---|
| `acp/mod.rs` | `//!` line, `mod` and `pub use` lines only | 1 |
| `acp/session.rs` | `AcpSession` and its `cache_warm`, `AcpStats`, `TurnTime` | 13–79, 128–153, 183–194 |
| `acp/capabilities.rs` | `Capabilities` and its `is_unknown`, `over` | 80–127, 155–182 |
| `acp/history.rs` | `SessionRecord`, `SessionsLsParams` (`sessions.ls`) | 195–245 |
| `acp/usage.rs` | `AcpUsage`, `Tokens` | 247–298 |
| `acp/emit.rs` | `EmitParams` (`emit`) | 299–311 |
| `acp/model.rs` | `ModelParams` (`acp.model`) | 313–321 |
| `acp/mode.rs` | `ModeParams` (`acp.mode`) | 323–331 |
| `acp/set.rs` | `Setting`, `SetParams`, `Applied` (`acp.set`) | 333–371 |
| `acp/models.rs` | `ModelsParams`, `SeenModels` (`models.ls`) | 372–408 |

Rule for new files: a method's params and result types go in a file named for the method's last word (`acp.foo`
→ `foo.rs`); a new session field goes in `session.rs`, a new capability flag in `capabilities.rs`.

`acp/mod.rs`, whole:

```rust
//! An ACP terminal's session, usage and the methods its bridge calls.

mod capabilities;
mod emit;
mod history;
mod mode;
mod model;
mod models;
mod session;
mod set;
mod usage;

pub use capabilities::*;
pub use emit::*;
pub use history::*;
pub use mode::*;
pub use model::*;
pub use models::*;
pub use session::*;
pub use set::*;
pub use usage::*;
```

`Capabilities::is_unknown` is private today and used by `AcpSession`'s serde attribute in another file after the
move, so it becomes `pub(crate)`. Nothing else changes visibility.

## Module boundaries

Unchanged layers: `shed-proto` uses nothing; `.drover/arch.toml`'s `proto` layer covers `crates/shed-proto/src/**`,
so the folder is in it. Inside the folder:

| file | may use |
|---|---|
| `session.rs` | `capabilities`, `crate::{EventKind, Policy}` |
| `history.rs`, `usage.rs`, `models.rs` | `crate::*` outside `acp/`, std, serde |
| each method file | `session` or `capabilities` types if it carries them, never another method file |
| `mod.rs` | its children only |

Callers outside `shed-proto` keep `shed_proto::X` and `shed_proto::acp::X`; neither path changes.

## Checks the slices run

- (1): `sh scripts/crates-publish-test.sh` exit 0; `.gatekeeper/run check --gate package` green in CI;
  `cargo publish --dry-run --no-verify --locked -p shed-cli -p shed-proto` packages shed-proto first.
- (2): `cargo test -p shed-proto`; `just generate` leaves `docs/protocol.md` and `docs/shed.openrpc.json`
  unchanged (`git diff --exit-code`); `drover arch-check` exit 0 with the lines in [adr.md](adr.md).
