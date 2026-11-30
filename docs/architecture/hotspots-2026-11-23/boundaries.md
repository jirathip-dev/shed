# Boundaries: who may call whom (#424)

For [adr.md](adr.md). No crate is added and no `[[layer]]` changes: every `may_use` stays as it is. The rules
below are inside crates. "arch" is `drover arch-check` on `.drover/arch.toml`; "build" is a build script or the
compiler.

## Rows

| row | may use | may not | enforced by |
|---|---|---|---|
| `shed-proto/record/<key>.md` | a type of `shed-proto`, by its path | any key but `type`; a missing type or prose | build |
| `shed-proto/methods/<stem>.md` | `script:` `read`, `guarded` or `refused` | leave `script:` out | build |
| `protocol_doc/examples/<stem>.rs` | `shed_proto`, its area's fixtures by `crate::<area>::` | another example (`super::`) | arch (`[[ban]]`); build (one arm per method, no `_`) |
| `shed-client/src/calls/<stem>.rs` | `self.call_raw` through `typed` and `unit`, the helpers in `lib.rs`, `proto::` types, another call on `self` | `conn::`: a call that knows its transport | arch (`[[ban]]`); the `client` layer as today |
| `shed-catalog/providers/<agent>/<part>.toml` | the record's keys | a key another part of the same agent sets; a key with no key file | the catalog's test |

What two rows share lives outside the folder: a fixture in the area's file, a client helper in `lib.rs`, a type
in its area's module.

## Who writes what

```
  shed-proto/record/*.md ─────┐
  shed-proto/methods/*.md ────┼─▶ shed-proto/build.rs ─▶ Provider, Method::in_script, the examples table
  protocol_doc/examples/*.rs ─┘
  shed-client/src/calls/*.rs ───▶ shed-client/build.rs ─▶ the body of `Calls`
  shed-catalog/providers/*/*.toml ─▶ shed-catalog/build.rs ─▶ BUILT_IN ─▶ Catalog::built_in (joins, refuses)
```

Each build script reads only folders of its own crate, through `build/collect.rs`. `shed-client`'s does not read
`shed-proto/methods/`: a method needs no client call, and a streamed one has none.

## Inside the split files

- **`registry/run/`.** Only `run/mod.rs` calls the phases, in its one order. A phase takes what it needs as
  arguments and returns its result; it does not call another phase. `launch::bridge` is still called from
  `Registry::run` and nowhere else.
- **`lane/`.** `mod.rs` owns `Lane` and its fields. `input.rs`, `hear.rs` and `account.rs` are `impl Lane` blocks
  that the drive loop in `mod.rs` calls. A driver sees only `lane/driver.rs` (`Driver` and the values it hands
  over); it never reaches into `Lane`. `bridge.rs` is the only file of `lane/` that starts the runtime or reads
  what the server passed to the process.
- **`drivers/acp/`.** `mod.rs` implements `Driver`; `wire.rs` turns the agent's messages into `Heard` and knows
  no `Lane`; `run.rs` starts and connects the agent. The tests under `tests/` drive a `Lane` through the fake
  agent in `tests/mod.rs`.
- **`shed-accounts/src/store/` and `check/`.** `check/` calls `Store`; `Store` calls no probe. `status.rs` is
  the check a caller runs: it calls the usage and balance probes. Every other probe calls `check/mod.rs` for
  `command` and `run`, and no other probe. `Token::expose` stays in `env.rs` and `proxy.rs`.
- **`shed-server/src/accounts/`.** Handlers under `methods/` call it, as today; `login.rs`, `spend.rs` and
  `beat.rs` share through `mod.rs`.
- **`shed-proto/src/accounts/`, `terminal/`, `agents/`.** Types only. `agents/record.rs` may name a section type
  from any area's module; no area's module names `Provider` except to implement a reader on it (`accounts/read.rs`,
  as `accounts.rs` does today).
