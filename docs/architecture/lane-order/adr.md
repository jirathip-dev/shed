# ADR: a lane's order: the run reaches the lane as one typed value (#445)

## Summary

Decision: when serve starts a lane's process it already sends it one private message, the one that carries the terminal. That message now also carries the whole run request as the caller sent it, plus the few things serve decided for it (which driver, the sandbox wrapper, whether the account was picked automatically, serve's own paths). The lane reads it once, at its start. Every per-option argument and `SHED_ACP_*` variable goes, with the four readers; a new run option is then one field of the run request and the code that uses it. The lane's command line shrinks to the agent's command. One finding corrects the issue: no saved command line is ever run again. A lane outlives serve and is taken back as the same process, so lanes of the previous release keep running untouched; serve reads a saved command line only to find the agent's command when a terminal is removed, and that part keeps its place.
Slices: one PR: the message's type with its sender and its reader; the old arguments, variables and readers deleted in the same PR; a check that fails a new `SHED_ACP_*` name outside serve's settings; the tests (a lane saved by the previous release is taken back, takes a turn and is closed on remove).
Open questions: (1) on macOS, between a self-update's swap of the binary and serve's handover (normally under a second, up to the next 5-minute pass when serve was too busy), a serve of the previous release starts its lanes from the new binary: such a lane ends at once with an argument error and the run must be sent again. Accept that, once, for this release (recommended: from then on the message tolerates fields it does not know or does not get), or keep reading the old arguments for one more release?

Status: proposed (architect lane, 2026-11-30), read on staging `9dde3ea`. [README.md](README.md) has how the
code reads, the shapes, the boundaries, the statechart and the tests.

## Question

How does a run option get from `run`'s params in serve to the lane's own process, so that a new option is one
field in one place? And what happens to the lanes and saved terminals of the release before?

## Where it stands

- **A run option is plumbed by hand, twice.** `drivers/launch.rs` turns the options into seven arguments
  (`--socket`, `--state`, `--policy`, `--agent`, `--providers`, `--stream`, `--why`) and six variables
  (`SHED_ACP_AUTO`, `_JUDGE`, `_RESUME`, `_MCP`, `_META`, `_HIBERNATE_AFTER`, plus `SHED_SANDBOX`). The lane's
  process reads them back in `acp_bridge.rs` (clap) and in four files through `config::var`: `lane.rs` (4
  reads), `drivers/acp.rs` (2), `drivers/stream.rs` (1), `launch.rs` (1). Each variable is also named in
  `LANE_ONLY` so the agent does not inherit it. Five of the six commits on `launch.rs` added an option's
  argument or variable, or its name to that list.
- **The lane never sees the request.** It gets pieces of it, so each new piece needs a new way in.
- **Serve already sends the lane a message at its start.** An ACP terminal's stderr is one end of a socket
  pair. Serve sends the terminal's file descriptor over it with the bytes `null`
  ([decision 0003](../../decisions/0003-acp-bridge.md)); the lane takes the terminal and ignores the bytes.
- **No saved command line is run again.** The issue says a restart replays it. Read in the code, a restart
  does this: a lane's process keeps running while serve is down and lends its terminal back on
  `pty-<name>.sock`; the new serve adopts it by its saved pid (`registry/load.rs`, `registry/handover.rs`; the
  test `a_lane_runs_on_across_a_serve_restart_and_its_client_reattaches`). A lane that is gone comes back
  `exited`; a `keep` terminal comes back as a shell (`shed run --acp` takes no `--keep`). The saved command
  line of an ACP terminal is read in one place: `drivers::acp::close`, on `rm`, takes what follows `--` as the
  agent's command to send `session/close`. It is also what `get` and `ls` show.
- **A lane of the previous release runs the previous build until it ends.** It read its arguments and
  variables once, at its start; hibernating and waking happen inside that process.
- **One variable is two things.** `$SHED_ACP_HIBERNATE_AFTER` is a host setting in serve's environment, which
  the lane inherits, and `no_hibernate` is sent by overwriting it with `0`.
- **Neither the orchestrator nor cooee reads the lane's command line or these variables**: a grep of one checkout of
  each on this host for `acp-bridge` and `SHED_ACP_` finds nothing.

## Options

How the value travels:

| | Option | Verdict |
|---|---|---|
| A | One JSON argument on the lane's command line | no: the command line is saved in the state file, shown by `get` and `ls` and visible in the process list; MCP servers' headers and the judge's command would be too |
| B | One variable holding the JSON | runner-up: it works, but it stays a variable: it must still be kept from the agent, it sits in the lane's environment for the lane's whole life, and one string is capped (128 KiB on Linux) for MCP servers, `meta` and the rest together |
| C | A 0600 file beside the state file, read and deleted by the lane | no: `env` and the MCP servers are "in memory only"; a crash between the write and the delete leaves them on disk |
| D | The start message serve already sends the lane with its terminal | **chosen** |
| E | The lane asks serve for its run over the server socket | no: a new API method that only serve's own child may call, and the lane needs the socket's path before it can ask, which is an argument again |

What the value is:

| | Option | Verdict |
|---|---|---|
| F | A new struct with a field per option, filled from `RunParams` | no: an option would be a field in `RunParams`, a field there and a line that copies it |
| G | `RunParams` whole, plus what serve decided | **chosen** |

The lanes of the release before:

| | Option | Verdict |
|---|---|---|
| H | The new lane also reads the old arguments and variables, for one release | no (open question 1): it keeps both ways alive, for a lane that is only ever started in the window between a swap and a handover |
| I | Nothing is read back: old lanes run on as they are, a new lane takes only the order | **chosen** |

## Decision

1. **The value is `Order`** (`crates/shed-server/src/lane/order.rs`): `run`, the `RunParams` as serve resolved
   them, and serve's decisions: its `socket`, `state` and `providers` paths, the `driver` (`Stream`, or `Acp`
   with the reason the stream driver was not used), `auto` (the account was picked by `auto`) and `wrap` (the
   sandbox prefix). It is internal to `shed-server`, where both its writer and its reader live; it is not in
   the API and `PROTOCOL` stays.
2. **It travels in the start message.** The bytes that are `null` today are the order as JSON; serve closing
   its end ends it. Serve's write waits at most 5 seconds, then the run fails `SPAWN_FAILED` and the process
   group is killed, as for any failed hand-over today.
3. **The lane's command line is `<shed> acp-bridge -- <agent command>`.** The agent's command stays there and
   only there (`run.cmd` arrives empty): it is what `ls` shows and what `close` reads, with the rule it already
   has, so a terminal saved by any release closes the same way. `run.env` arrives empty too: the lane has it as
   its environment, as today.
4. **The lane reads the order once**, first thing in `lane::bridge`, and passes `&Order` down. The seven
   arguments, the six variables, `SHED_SANDBOX`, `LANE_ONLY`'s run names and the readers are deleted in the
   same PR. `$SHED`, the terminal's name for every program in it, stays as it is.
5. **`$SHED_ACP_HIBERNATE_AFTER` is only the host's setting**, read by `config::hibernate_after()`;
   `no_hibernate` is `order.run.no_hibernate`. It is the one name `launch::agent` still keeps from the agent.
6. **The order tolerates another release's order**: unknown fields are ignored and missing ones take their
   default. Serve and its lanes are the same build except in the window of open question 1, so this is for
   every later release's window.
7. **Lanes of the previous release are left alone.** They are adopted, listed, killed and closed as today. A
   lane started with the previous release's arguments by this build's binary is not served: it exits 2 on its
   arguments, and its terminal is `exited`.
8. **The lesson is a check, not a rule line**: a `[[ban]]` on `SHED_ACP_` outside `config/`, and a test that a
   lane's whole command line is the agent's command.
9. **`drivers/launch.rs` stays `shared`, and its limit comes down from 170 to 110.** After the change it is
   about 95 lines of one concern: what serve decides for a lane, and how an agent's process is started. A run
   option no longer edits it; the limit is the tripwire if something else starts to.
10. **Not done.** `RunParams` and `TerminalInfo` keep their fields. `$SHED_TURN_IDLE_TIMEOUT` stays a host
    setting the lane inherits. No new dependency, crate, API method or error code.

## Consequences

- A new run option is a field of `RunParams` and its use. `RunParams`' file stays the one place options meet,
  one line each; that is the public API and cannot be spread further (#424 keeps it `shared` under a limit).
- A lane's options are in no command line, no environment and no file. `ps`, `get`, `ls` and the state file
  show the agent's command only. The agent can no longer read the lane's judge command or sandbox prefix from
  the lane's environment.
- `get` and `ls` show a shorter `cmd` for ACP terminals. A caller that parsed the old arguments out of it would
  break; none is known (see above).
- An order over the socket's buffer (8 KiB on macOS, about 208 KiB on Linux) makes serve's write wait until the
  lane's process reads it, inside `run`, which holds the registry: the time a `shed` process takes to start.
  Run here as a scratch script outside the repo, macOS: a terminal and 100,000 bytes over a socket pair given
  as a child's stderr arrive whole, the terminal with the first read; the write took 61 ms against a Python
  child and 578 ms against one that slept 0.5 s first; a write to a child that never reads fails after its
  timeout. `acp_bench`'s `ready` numbers before and after go in the PR body.
- One release's window (open question 1). Today the same window breaks only when a release adds a required
  argument; after this release it never does, since a lane takes whatever fields its serve sent.
- A binary rolled back by hand under a running serve of this release has the mirror problem (the old lane
  exits 2 on the new arguments) until serve is restarted.
- #424's slice 6 splits `registry/run.rs`, `lane.rs` and `drivers/acp.rs` by concern. Neither needs the other
  first: whichever lands second makes the same edits in the files it finds, in one update round.
- `machines/acp.rs` asserts the old arguments of a remote lane and changes with them.

Run here: the arch check on a copy of staging `9dde3ea` with the `[[ban]]` below and a
`HIBERNATE_VAR` line added to `config/mod.rs` exits 1 with 15 findings, all in `launch.rs`, `lane.rs`,
`drivers/acp.rs` and `drivers/stream.rs`, none in `config/`; without the ban it exits 0. The scratch script
above. Not run: any of the change itself, the socket script on Linux, and which path a Linux serve names for
its own binary after a swap.

## Open questions for the owner

1. **The window between swap and handover.** A self-update renames the new binary over the old one, then asks
   serve to hand over. Until serve has, on macOS it starts lanes from the path it was started from, which is
   now the new binary, with the previous release's arguments. With this change such a lane exits 2 at once;
   the terminal shows `exited`, and the next run after the handover works. The window is normally under a
   second; it lasts until the next 5-minute pass when serve was too busy to drain. Recommended: accept it,
   once. The other way keeps the seven arguments and six variables readable for one release and needs an
   issue to delete them afterwards.

## The repo's `arch.toml` lines

A new table, below the existing `[[ban]]` tables:

```toml
[[ban]]
pattern = "SHED_ACP_"
paths = ["crates/*/src/**"]
except = ["crates/shed-server/src/config/**"]
reason = "a run option is a field of RunParams, which the lane is handed whole (lane/order.rs); a host setting is read in config"
```

`drivers/launch.rs`, when #424's slice 0 has landed (it adds the file to `shared` with a limit of 170): the
limit in its `[[size]]` table becomes 110. When it has not: this PR adds both, and slice 0 leaves them as they
are.

```toml
shared = ["crates/shed-server/src/drivers/launch.rs"]   # appended, unless slice 0 did

[[size]]
paths = ["crates/shed-server/src/drivers/launch.rs"]
max_file_lines = 110
```

If the file lands over 110, the PR sets the limit to the landed size rounded up to the next ten and says so in
its body.
