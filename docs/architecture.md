# Architecture

shed is one binary built from the crates under `crates/`; the main ones are drawn below. The core holds all the logic and knows nothing about sockets
or the CLI; the server puts it behind a socket; the binary only parses arguments and wires the rest.

```
                    ┌──────────────┐
                    │     shed     │  the binary: `shed-commands`, the thin client, + `shed serve`
                    └──┬────────┬──┘
                       │        │
         ┌─────────────▼┐      ┌▼─────────────┐
         │ shed-server  │      │  shed-lane   │  the ACP and stream bridge inside a terminal
         └─────────────┬┘      └┬─────────────┘
  socket, JSON-RPC,    │        │
  registry, machines   │        │
                    ┌──▼────────▼──┐
                    │  shed-host   │  what both use: config, records, files, limits, events
                    └──┬────────┬──┘
                       │        │
          ┌────────────▼┐      ┌▼─────────────┐
          │  shed-core  │      │  shed-proto  │  API types + JSON-RPC method list
          └─────────────┘      └──────────────┘
  terminals, screen model,
  persistence, process trees; no sockets
```

`shed-proto` re-exports its parts, one crate per area (`shed-proto-flow`, `-acp`, `-machine`, `-accounts`, `-agents`,
`-terminal`, `-events`), so `cargo check` builds them side by side and a crate that needs one area waits for that one
only. A plain record there is marked `#[cfg_attr(false, record)]`, which compiles to nothing: `shed-gen` reads the
item and writes its codec, a table that `shed-record` walks, to the crate's `generated/tables/`, and the module joins
it with `shed_record::tables!`. The table follows the item's `serde(...)` attributes, which stand in
`cfg_attr(feature = "schema", ...)` as only the JSON schema's derive reads them. An `Option` field is left out while it is `None`; one
marked `#[cfg_attr(false, null)]` is sent as `null`. An enum with data, or a record with `flatten`, derives serde's
`Serialize` and `Deserialize` instead; its `Option` fields say `null` or, in every build that derives `Serialize`,
`skip_serializing_if`, or `shed-gen` refuses them.

No crate has a build script or a proc macro of shed's own that must be built and run before the code can be checked.
What is written from a folder of rows (`Method`, the handlers' `match`, the CLI's `Command`, the flow tables) is committed
in the crate's `generated/` folder and joined with `include!`. After a change to a row or a record, `just generate`
writes them (`SHED_BLESS=1 cargo nextest run -p shed-gen` writes these alone), and `shed-gen`'s test fails while one is
stale, or while a `generated/` folder holds, at any depth, a file that no row writes. It writes and
removes nothing while the path to a generated file goes through a symlink. The one build script left is the binary's: it asks git for the commit `shed --version` prints, and the binary
hands it to `shed_proto::set_build`.

The commands are a crate of their own, `shed-commands`, which does not use `shed-server`; the binary hands it `shed serve`
as a `Serve`. `shed-server` never depends on `shed-lane`: `shed serve` passes it three
functions in `Hooks`. `close` ends a gone terminal's ACP session and `config` writes the MCP servers in the form an
agent's record reads, both from the bridge; `doctor` runs the checks `shed doctor` prints, from the binary.

Arrows point at dependencies. `shed-core` depends on no other workspace crate; CI checks it (core/arch's
`[[layer]]` rules in the repo's `arch.toml`). The other crates (client, catalog, pattern, search, script, accounts,
cloud, secrets, tools, skills) and the layers each may use are listed in the repo's `rules.md`. See [decisions/0001-workspace-layout.md](decisions/0001-workspace-layout.md). ACP agents run
through a bridge inside an ordinary terminal ([decisions/0003-acp-bridge.md](decisions/0003-acp-bridge.md)).

`shed serve` runs on one tokio runtime (at most 4 workers): connections, streams, terminal watchers and the
samplers are tasks, and each terminal's PTY is read by a plain thread of its own. Events sit in one shared log
that each `events` client drains from its own cursor. The CLI stays synchronous. See
[decisions/0004-tokio.md](decisions/0004-tokio.md).
