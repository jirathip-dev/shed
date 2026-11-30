# A lane's order: the run reaches the lane as one typed value (#445)

## Summary

Decision: when serve starts a lane's process it already sends it one private message, the one that carries the terminal. That message now also carries the whole run request as the caller sent it, plus the few things serve decided for it (which driver, the sandbox wrapper, whether the account was picked automatically, serve's own paths). The lane reads it once, at its start. Every per-option argument and `SHED_ACP_*` variable goes, with the four readers; a new run option is then one field of the run request and the code that uses it. The lane's command line shrinks to the agent's command. One finding corrects the issue: no saved command line is ever run again. A lane outlives serve and is taken back as the same process, so lanes of the previous release keep running untouched; serve reads a saved command line only to find the agent's command when a terminal is removed, and that part keeps its place.
Slices: one PR: the message's type with its sender and its reader; the old arguments, variables and readers deleted in the same PR; a check that fails a new `SHED_ACP_*` name outside serve's settings; the tests (a lane saved by the previous release is taken back, takes a turn and is closed on remove).
Open questions: (1) on macOS, between a self-update's swap of the binary and serve's handover (normally under a second, up to the next 5-minute pass when serve was too busy), a serve of the previous release starts its lanes from the new binary: such a lane ends at once with an argument error and the run must be sent again. Accept that, once, for this release (recommended: from then on the message tolerates fields it does not know or does not get), or keep reading the old arguments for one more release?

Status: proposed (architect lane, 2026-11-30), read on staging `9dde3ea`. The question, the options, the
decision, its consequences and the `.drover/arch.toml` lines: [adr.md](adr.md). This file has how the code reads,
the shapes, the boundaries, the statechart, the tests and what is deleted.

## How it reads

**A PR that adds a run option** (say `quiet`, ACP only) touches two places and nothing between them:

```rust
// crates/shed-proto/src/terminal.rs: the definition
/// ACP: say nothing on the screen between turns.
#[serde(default, skip_serializing_if = "std::ops::Not::not")]
pub quiet: bool,

// crates/shed-server/src/lane.rs: the use
if order.run.quiet { … }
```

No argument, no variable, no reader, no line in `drivers/launch.rs`, `registry/run.rs` or the CLI's
`acp_bridge.rs`. (Its `shed run --quiet` flag and its changelog line are the option's own files, as today.)

**Serve, starting a lane** (`registry/run.rs`; `launch::bridge` and `launch::vars` are gone):

```rust
let (account, auto) = self.account(&mut p)?;
let driver = match &p.acp {
    Some(_) => Some(launch::lane(&mut p, &self.path, &self.providers)?),
    None => None,
};
…
let (sandboxed, wrap) = self.wrapped(&name, &mut p, &mut vars)?;
let order = driver.map(|driver| Order {
    run: launch::sent(&p),
    socket: self.socket.clone(),
    state: self.path.clone(),
    providers: self.providers.clone(),
    driver,
    auto,
    wrap,
});
let term = spawn(size(p.rows, p.cols), &cmd, &p.cwd, p.idle_after, &history, &vars, order.as_ref())?;
```

`launch::lane` keeps serve's decisions (the driver, the model's arguments, the installed adapter) and sets `p.cmd`
to the lane's command line; `launch::sent` is `p` without `cmd` and `env`. `spawn` hands the order with the
terminal:

```rust
let term = Terminal::spawn_with(cmd, cwd, env, size, history, theirs.map(Into::into))?;
if let (Some(ours), Some(order)) = (ours, order) {
    order.hand(ours, term.master()?.as_fd())?;
}
```

**The lane's process** (`crates/shed/src/cmd/acp_bridge.rs`, then `lane::bridge`):

```rust
pub struct Args {
    #[arg(last = true, required = true)]
    cmd: Vec<String>,
}

pub fn bridge(cmd: &[String], cwd: &Path) -> Result<i32, Error> {
    let (pty, order) = Order::take(io::stderr())?;
    let agent = order.run.acp.as_deref().unwrap_or_default();
    let rules = Catalog::load(&order.providers).0.by_id(agent).cloned().unwrap_or_default();
    …
}
```

and each option is read where it is used, from the order:

```rust
let resume = order.run.resume.clone();                          // was $SHED_ACP_RESUME
lane.judge = Judge::of(&order.run, name, cwd);                  // was $SHED_ACP_JUDGE
lane.auto = order.auto.then(|| (order.run.account.clone(), order.socket.clone()));   // was $SHED_ACP_AUTO
acp::Launch::new(&order.run)                                    // mcp_servers, meta: was two variables
launch::agent(program, args, cwd, account, &order.wrap)         // was $SHED_SANDBOX
hibernate_after(order.run.no_hibernate, config::hibernate_after(), cache_lifetime)
```

**What a caller sees.** `shed get` of an ACP terminal:

```
before  cmd: [".../shed", "acp-bridge", "--socket", "…", "--state", "…", "--policy", "ask", "--agent", "claude",
              "--providers", "…", "--stream", "--", "claude", "-p", …]
after   cmd: [".../shed", "acp-bridge", "--", "claude", "-p", …]
```

Nothing else in the API changes: `RunParams`, `TerminalInfo`, every method and `PROTOCOL` stay.

## Shapes

`crates/shed-server/src/lane/order.rs`, the only file that knows how the value travels. An `Order` is what serve
hands a lane's process as it starts it: the run, and what serve decided for it.

```rust
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Order {
    pub(crate) run: RunParams,
    pub(crate) socket: PathBuf,
    pub(crate) state: PathBuf,
    pub(crate) providers: PathBuf,
    pub(crate) driver: Driver,
    pub(crate) auto: bool,
    pub(crate) wrap: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Driver {
    Stream,
    Acp { why: Option<String> },
}

impl Order {
    pub(crate) fn hand(&self, to: UnixStream, pty: BorrowedFd<'_>) -> io::Result<()>;
    pub(crate) fn take(from: impl AsFd + Read) -> Result<(OwnedFd, Self), Error>;
}
```

- `run` is the request after serve's own steps: `account` names the account in use (also when `auto` picked it),
  `policy` is always set, `parent` has its full name. `cmd` and `env` arrive empty: the lane has them as its own
  arguments and environment, and `env` is still nowhere else. `name` is not in it: a lane's name is `$SHED`, as
  for every program in a terminal (a warm spare is renamed while it runs).
- `Driver::Acp { why }`: `why` is set when the record asked for the stream driver and serve could not use it.
  It replaces `--stream` and `--why`, which could be given together. Its default is `Acp { why: None }`.
- `wrap` is the sandbox prefix put before the agent's command; empty means none.
- No `deny_unknown_fields`, and `#[serde(default)]` on the struct: an order from a serve one release older or
  newer still reads. `Policy` derives `Default` (`ask`) so that default is written once.

On the wire: the socket pair serve already gives a lane as its stderr
([decision 0003](../../decisions/0003-acp-bridge.md)) carries one message, as today. Its file descriptor is the
terminal; its bytes, `null` until now, are the order as one JSON object, ended by serve closing its end.
`handover::hand_over` writes all of its bytes (today it sends once and does not look at the count); `Order::take`
is one `take_over`, then a read to the end. Serve's write waits at most 5 seconds.

## Boundaries

| module | holds | may call |
|---|---|---|
| `lane/order.rs` (new) | `Order`, `Driver`, `hand`, `take` | `handover::{hand_over, take_over}`, `shed_proto` |
| `drivers/launch.rs` | serve's decisions for a lane (`lane`, `sent`), and `agent`, which starts an agent's process with its wrap and without the host's own settings | `agents`, `providers`, `drivers::choose`, `shed_core::runner` |
| `registry/run.rs` | builds the `Order`, passes it to `spawn` | `launch::{lane, sent}`, `Order::hand` |
| `lane.rs`, `drivers/acp.rs`, `drivers/stream.rs` | read their options from `&Order` | `Order::take` (only `lane::bridge`), `launch::agent` |
| `config/` | `hibernate_after()`: the host's `$SHED_ACP_HIBERNATE_AFTER`, the one `SHED_ACP_*` name left | the environment |
| `crates/shed/src/cmd/acp_bridge.rs` | `cmd` only | `lane::bridge(cmd, cwd)` |

Rules, each with its enforcer:

- No `SHED_ACP_` name in `crates/*/src/**` outside `crates/shed-server/src/config/**`: a new `[[ban]]`
  (`core/arch`). Today it finds 15 lines, all in the four files this PR empties of them.
- `Order` is built in `registry/run.rs` only and taken in `lane::bridge` only: it is `pub(crate)`, and
  `drivers/acp.rs` (also run inside serve, to close a session) takes `&Order` or the wrap as an argument, never
  the environment.
- A lane's command line is `<shed> acp-bridge -- <agent command>`: a test asserts it whole.

## Statechart: one lane start

```mermaid
stateDiagram-v2
    [*] --> spawned: serve starts the lane's process
    spawned --> handed: serve wrote the terminal and the order (5 s at most)
    spawned --> failed: the write failed or timed out
    failed --> [*]: process group killed, run answers SPAWN_FAILED
    handed --> serving: the lane took both, order read to its end
    handed --> refused: no terminal, or the bytes are no order
    refused --> [*]: exit 1, the reason on its screen
    serving --> [*]: the lane's own states (docs/flows.md), unchanged
```

`refused`: the lane points its stderr at its terminal before it ends, as it does after a good take, so the reason
is on the screen and not written to the closed socket. A lane started with another release's arguments ends
before it reads anything: it exits 2 on its arguments, and its terminal is `exited`.

Who started a lane, and what happens to it:

| lane started by | its process is | got its options from | what happens |
|---|---|---|---|
| the previous release, still running | the previous build | its own arguments and variables, at its start | this release's serve takes it back by its terminal socket, same pid; `rm` finds the agent's command after `--` in the saved command line |
| this release | this build | the order | the same |
| the previous release's serve, binary already swapped (open question 1) | this build | old arguments, `null` | the lane exits 2 at once; its terminal is `exited`; a run after the handover works |

## Tests

Each drives the real binary (`crates/shed/tests`), except the last.

1. **The AC's saved terminal** (`acp/restart.rs`): start a lane on the fake agent with `--closed FILE`; stop
   serve; rewrite its saved `cmd` to the previous release's form (`acp-bridge --socket … --state … --policy ask
   --agent fake --providers … -- python3 fake_acp.py …`); start serve. It is `running` with the same pid, takes
   a turn, and `rm` writes its session id to FILE. A test cannot run the previous release's binary; the saved
   command line is the part of that release this serve reads.
2. **Nothing but the agent's command** (`run_env.rs`): a run with a judge, MCP servers, `meta` and
   `--no-hibernate` has `cmd == [shed, "acp-bridge", "--", agent…]`, and the agent's environment has no
   `SHED_ACP_*` and no `SHED_SANDBOX` (the fake agent's `env` prompt).
3. **An order larger than the socket's buffer** (`acp/`): a 300 KiB `meta` reaches `session/new` unchanged (the
   fake agent's `--meta FILE` compares it). 300 KiB is over macOS's 8 KiB and Linux's 208 KiB buffers.
4. **The suites that exist** stay green unchanged in what they assert: judge, resume, MCP, meta, hibernate,
   warm, stream, `run_account`, `run_auto`, `sandbox`. `machines/acp.rs` asserts the remote lane's new command
   line and still that no local path is in it.
5. **Unit** (`lane/order.rs`): an order with an unknown field and without `wrap` reads; `null` is refused with
   "no order from shed serve".

## Deleted in the same PR

- The argument list `launch::bridge` builds, `launch::vars` (its `SHED=<name>` line moves to `Registry::run`),
  `AUTO_ACCOUNT`, `JUDGE` and `LANE_ONLY`'s six run names (the host's hibernate setting is the one name `agent`
  still keeps from the agent).
- `sandbox::WRAP_VAR` and the `SHED_ACP_AUTO` entry `Registry::account` puts into the run's `env`.
- `acp::Launch::from_env`, `stream::Launch::from_env`, `Lane::bridged`'s two reads, `lane::run`'s two reads.
- `acp_bridge.rs`'s seven options, and the tuples `lane::bridge` takes them in.
- The mention of `$SHED_ACP_RESUME` in `RunParams::resume`'s doc line (`just generate` rewrites the two API docs).

`src/` net: about −15 lines (estimate); tests about +90. Docs: `docs/acp/how-it-works.md` gets the new command
line and one sentence on the order; `changelog.d/changed-445-unreleased.md`.
