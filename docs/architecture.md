# Architecture

shed is one binary built from eleven crates; the four main ones are drawn below. The core holds all the logic and knows nothing about sockets
or the CLI; the server puts it behind a socket; the binary only parses arguments and wires the rest.

```
             ┌──────────────┐
             │    shed     │  the CLI binary: thin client + `shed serve`
             └──────┬───────┘
                    │
             ┌──────▼───────┐
             │ shed-server │  socket, JSON-RPC, events stream, machines over SSH
             └───┬──────┬───┘
                 │      │
     ┌───────────▼┐    ┌▼─────────────┐
     │ shed-core │    │ shed-proto  │  API types + JSON-RPC method list
     └────────────┘    └──────────────┘
  terminals, screen model, state machine,
  persistence, process trees; no sockets
```

Arrows point at dependencies. `shed-core` depends on no other workspace crate; CI checks it (core/arch's
`[[layer]]` rules in the repo's `arch.toml`). The other crates (client, catalog, pattern, search, script, accounts,
secrets) and the layers each may use are listed in the repo's `rules.md`. See [decisions/0001-workspace-layout.md](decisions/0001-workspace-layout.md). ACP agents run
through a bridge inside an ordinary terminal ([decisions/0003-acp-bridge.md](decisions/0003-acp-bridge.md)).

`shed serve` runs on one tokio runtime (at most 4 workers): connections, streams, terminal watchers and the
samplers are tasks, and each terminal's PTY is read by a plain thread of its own. Events sit in one shared log
that each `events` client drains from its own cursor. The CLI stays synchronous. See
[decisions/0004-tokio.md](decisions/0004-tokio.md).
