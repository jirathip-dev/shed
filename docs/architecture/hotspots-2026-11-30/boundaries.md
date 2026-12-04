# Boundaries: who may call whom (#491)

For [adr.md](adr.md). No crate is added and no `[[layer]]` changes: every `may_use` stays as it is. The rules for
record keys, method files, examples, client calls, record parts and the split `store/`, `check/`, `accounts/`,
`lane/`, `drivers/acp/` and `registry/run/` are
[those of 2026-11-23](../hotspots-2026-11-23/boundaries.md). Below is what this plan adds. "arch" is
`drover arch-check` on `.drover/arch.toml`; "build" is a build script or the compiler.

## Rows

| row | may use | may not | enforced by |
|---|---|---|---|
| `shed-proto/src/events/<acp or server>/<kind>.rs` | one variant; a type of `shed-proto`, std or `serde_json`, by its path | a second variant; a name other than its stem; anything outside `enum Kind { … }` | build; `local/rows-fmt` for its format |
| `shed/src/cmd/account/<action>.rs` | `shed_client`, `crate::cx`, `crate::out`, `crate::account` | another action or command (`super::`, `cmd::`) | arch (the two `[[ban]]`s on `crates/shed/src/cmd/**`, as they stand) |
| `shed-catalog/tests/records/<key>.rs` | `shed_catalog`, `shed_proto`, the helpers in `main.rs` | another key's file | the compiler: a test file exports nothing |
| `docs/acp/record-keys.md` (from slice 2) | nothing: it is written | a hand edit | `local/generated` |

What two rows share lives outside the folder: a payload type in `events.rs` or its area's module, the account
table in `crates/shed/src/account.rs`, a test helper in `main.rs`.

## Who writes what

```
  shed-proto/src/events/*/*.rs ──▶ shed-proto/build.rs ──▶ EventKind, EventKind::is_acp
  shed-proto/record/*.md ────────▶ shed-proto/build.rs ──▶ Provider
                          └──────▶ the protocol_doc test (SHED_BLESS) ──▶ docs/acp/record-keys.md
  shed/src/cmd/*.rs ─────────────▶ shed/build.rs ──▶ Command and its dispatch          (as today)
  shed/src/cmd/account/*.rs ─────▶ shed/build.rs ──▶ Action and its dispatch
```

Each build script reads only folders of its own crate, through `build/collect.rs`.

## Inside the split files

- **`registry/emit.rs`.** `Registry::emit` is the only caller of `note` and `Registry::after`. A function for a
  kind changes the entry it is handed and returns a `Noted`; it does not reach `Registry`, the account store or
  the timings file. `Registry::after` is the only code in `registry/` that calls `crate::accounts::spent`,
  `crate::accounts::quota` or `crate::providers::record_timing`.
- **`registry/acp.rs`.** `model`, `set` and `use_account` turn a request into an input for the lane; none of
  them emits.
- **`shed/src/account.rs`.** Called by the actions under `cmd/account/`; it prints through `cx` and calls no
  command.
- **`events.rs`.** The server's `emit` decides which kinds a bridge may send through `is_acp`, plus its own
  exception for `account`, as today: no code names the folder a kind's file is in.
