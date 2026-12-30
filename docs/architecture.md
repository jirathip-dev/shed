# Architecture

shed is one binary built from the crates under `crates/`; the main ones are drawn below. The core holds all the logic and knows nothing about sockets
or the CLI; the server puts it behind a socket; the binary only parses arguments and wires the rest.

```
                    ┌──────────────┐
                    │     shed     │  the CLI binary: thin client + `shed serve`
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
only. A wire type there is declared with `#[shed_record::record(...)]`, which adds the derives every one has and leaves an
`Option` field out while it is `None`; a field marked `#[record(null)]` is sent as `null`. A plain record derives
`shed_record::Record`: it reads serde's own `#[serde(...)]` attributes but writes a table that `shed-record` walks,
which costs the compiler about a third of serde's derive. An enum with data, or a record with `flatten`, lists serde's
`Serialize` and `Deserialize` instead. `shed-server` never depends on `shed-lane`: `shed serve` passes it three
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
