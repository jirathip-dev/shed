# Slots: a line of heavy commands on each machine

Each machine's shed keeps one line of slots for heavy commands (#785, slice H3 of the hosts ADR,
[docs/architecture/hosts/](../architecture/hosts/README.md)). Which commands are heavy, the limit numbers per host
and what a late command does are the caller's; shed keeps the line and admits from it.

## The line

A ticket names its `kind` (`build`, `test`), its `holder` (a lane's key) and its `cmd`. The waiting tickets are
admitted in order, each while fewer than `max` run and fewer than its kind's limit run of its kind; a ticket held
back by its kind does not hold back the ones behind it.

```
 slot.take ─▶ waiting ──── first in line with a slot and its kind free ───▶ running ── connection closes ─▶ gone
                 │ `wait_s` pass                                                       or slot.free
                 ▼
               late: answered `admitted: false` and out of the line
```

A slot is a lease of the connection that took it: it ends with `slot.free` or when that connection closes, however
the holder ended, and the next waiter is admitted at once. A connection holds one slot; a second `slot.take` gives
up the first. A waiting caller whose connection closes leaves the line.

## Methods

| method | params → result | |
|---|---|---|
| `slot.take` | `Slot` → `Taken` | answers when admitted, or `admitted: false` once `wait_s` have passed |
| `slot.free` | `{}` → `{}` | ends this connection's slot early |
| `slot.ls` | `{machine?}` → `Slots` | the limits and the line: running first, then waiting |
| `slot.limits` | `SlotLimits` → `{}` | kept in `slots.json` beside the state file; unset is 3 slots and no kind limit |

`exec`'s `slot` takes a slot on the machine the command runs on and holds it until the command ends; not admitted
within its `wait_s` is `IO` and nothing ran. An `exec` whose connection closes while it waits leaves the line and
never runs; once admitted it runs to its end. One sent to another `machine` waits on the held link's connection, so
it leaves that line only at its `wait_s`. The inside socket serves `slot.take` and `slot.free`, so a sandboxed
command can wait in the line. The line itself is in memory: a restarted server starts with an empty one and the
limits from `slots.json`.

## The CLI

```sh
shed slot run build --wait 30m -- cargo test      # waits, then runs cargo test as its child; its exit code
shed slot run build --wait 30m --late fail -- cargo test   # exits 75 when no slot came in time
shed slot ls --on box                              # max 3  kinds build=1, then KIND HOLDER STATE SINCE CMD
```

`shed slot run` holds its connection while the command runs, so a killed `shed slot run` frees its slot. Its
`--holder` defaults to `pid <N>` of itself.

## Where it lives

| part | file |
|---|---|
| the wire types | `crates/shed-proto-machine/src/slot.rs`; each method's record in `crates/shed-proto/methods/slot_*.md` |
| the line and its admission, no I/O | `crates/shed-host/src/slots.rs` |
| the shared line, the lease, `slots.json` | `crates/shed-host/src/slots/held.rs` |
| the handlers | `crates/shed-server/src/methods/slot_*.rs`; `exec`'s `slot` in `methods/exec.rs` |
| `shed slot run` and `ls` | `crates/shed-commands/src/cmd/slot.rs` |
