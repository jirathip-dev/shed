# Shapes: row files, what the build writes, and the file maps (#424)

Formats and sketches for [adr.md](adr.md). Rust here shows shape, not final code; `…` stands for what stays as it
is today. The collector is `build/collect.rs` (`rows`, `records`, `Row::module`, `write`), as in #246.

## A record key (slice 1)

`crates/shed-proto/record/<key>.md`. The stem is the key. One key, `type`, then a blank line and the prose, which
becomes the field's doc line:

```
type: Option<crate::StaleLock>

A lock a killed agent leaves in its config folder, cleared before a start once stale.
```

A type outside std's prelude is written with its path (`crate::StaleLock`, `std::collections::BTreeMap<…>`), so
the written struct needs no import list. `shed-proto/build.rs` writes, in stem order, into `OUT_DIR/record.rs`,
which `agents/record.rs` includes above its hand-written `impl Provider`:

```rust
/// What shed knows about one agent, as data: …
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(default, deny_unknown_fields)]
pub struct Provider {
    #[doc = "The ACP agent id (`shed agents add <id>`)."]
    pub id: String,
    …
    #[doc = "A lock a killed agent leaves in its config folder, cleared before a start once stale."]
    pub stale_lock: Option<crate::StaleLock>,
}
```

The build fails, naming the file, on a key other than `type`, no `type`, or no prose. 41 files replace 41 fields.

## The script class (slice 1)

`crates/shed-proto/methods/<stem>.md` gains a ninth key, required, one of three values:

```
wire: account.answer
params: AccountAnswer
script: refused
```

The build writes `in_script` into the `impl Method` it already writes; `Access` stays in `script.rs`:

```rust
/// How the method may be called inside a script.
#[must_use]
pub const fn in_script(self) -> crate::Access {
    match self {
        Self::Agents | Self::Get | … => crate::Access::Read,
        Self::AccountAdd | Self::Exec | … => crate::Access::Guarded,
        Self::AccountAnswer | Self::Attach | … => crate::Access::Refused,
    }
}
```

A method file with no `script:` key, or another value, fails the build naming the file.

## An example (slice 1)

`crates/shed-proto/tests/protocol_doc/examples/<stem>.rs`, the method file's stem, one function:

```rust
use serde_json::{Value, to_value};
use shed_proto::AccountAdd;

pub(crate) fn example() -> (Value, Value) {
    let params = AccountAdd { provider: "claude".into(), name: "work".into(), … };
    (to_value(params).unwrap(), to_value(crate::accounts::work()).unwrap())
}
```

The build writes `OUT_DIR/examples.rs`, which `protocol_doc/main.rs` includes in place of today's `example`:

```rust
#[path = "…/examples/account_add.rs"]
mod account_add;
…
fn example(method: Method) -> (Value, Value) {
    match method {
        Method::AccountAdd => account_add::example(),
        …
    }
}
```

One arm per method file and no `_` arm: a method with no example file is a compile error in the test. `hello`,
`heartbeat` and `rpc.discover` become rows like the others. An area's file (`accounts.rs`, `machine.rs`, `acp.rs`,
…) keeps what several examples or the other tests share (`work()`, `sample()`, `events()`), `pub(crate)`.

`Account` gains `Default` (its `AccountState` has one). The fixtures then read:

```rust
pub(crate) fn work() -> Account {
    Account {
        provider: "claude".into(),
        name: "work".into(),
        state: AccountState::Ready,
        usage: Some(…),
        token: Some(…),
        runs: 1,
        preferred: true,
        ..Account::default()
    }
}
```

## A client call (slice 3)

`crates/shed-client/src/calls/<stem>.rs`, the method file's stem, holds every typed call over that method, each
exactly as it stands in the trait today, with API types written `proto::Name`:

```rust
/// Logs the account out and removes it.
fn account_rm(&self, provider: &str, name: &str) -> Result<(), Error> {
    unit(self, Method::AccountRm, &account(provider, name))
}
```

`wait.rs` holds `wait`, `wait_state` and `wait_output`; `input.rs` holds `prompt`, `approve` and `cancel`.
`shed-client/build.rs` writes `OUT_DIR/calls.rs`, the rows in stem order inside one macro call:

```rust
calls! {
    /// Logs the account out and removes it.
    fn account_rm(&self, …) -> Result<(), Error> { … }
    …
}
```

`lib.rs` keeps the trait's head, the helpers the rows share (`typed`, `unit`, `target`, `account`, `names`,
`to_bridge`) and nothing per method:

```rust
macro_rules! calls {
    ($($call:tt)*) => {
        /// The typed calls, written once over [`Calls::call_raw`]; every error is one [`Error`].
        #[expect(clippy::missing_errors_doc, reason = "…")]
        pub trait Calls {
            /// Calls `method` with `params` and gives back its raw result.
            fn call_raw(&self, method: Method, params: Value) -> Result<Value, Error>;
            $($call)*
        }
    };
}
include!(concat!(env!("OUT_DIR"), "/calls.rs"));
```

The gate, `.gatekeeper/gates/rows-fmt.toml`: `rustfmt --check --edition 2024 crates/shed-client/src/calls/*.rs`.

## A record's parts (slice 4)

`crates/shed-catalog/providers/<agent>/<part>.toml`. A part is a TOML file of whole top-level keys and tables of
the record; its name says what it is for. `claude/` today:

| part | holds |
|---|---|
| `agent.toml` | `id`, `agent`, the limit and login-expired lines, `install`, models, efforts, the caller name |
| `accounts.toml` | the login, status and logout commands, the folder and token variables, the setup and session files, `scrub`, `[status_read]`, `[usage]`, `[token]`, `[remote_login]`, `[credentials]` |
| `tokens.toml` | `[quota]`, `[cache]` |
| `proxy.toml` | `[proxy]` |
| `sandbox.toml` | `[sandbox]` |
| `stale_lock.toml` | `[stale_lock]` |
| `stream.toml` | `[stream]` and its tables |

A small record is a folder with one part, `agent.toml`. `shed-catalog/build.rs` writes, and the crate joins:

```rust
const BUILT_IN: &[(&str, &[(&str, &str)])] = include!(concat!(env!("OUT_DIR"), "/providers.rs"));

fn joined(agent: &str, parts: &[(&str, &str)]) -> Result<Table, String>
```

`joined` parses each part and refuses a top-level key two parts set (``claude: `login` is set by accounts.toml and
agent.toml``). `Catalog::built_in` puts the joined table as it puts a file's today. A unit test asserts every
built-in record joins and parses, so the refusal, and serde's of an unknown key, fail a test and name the part.
The host's `<config>/providers/<agent>.toml` is read as today.

## Starting a run (slice 6)

`registry/run/mod.rs` keeps `Registry::run` as the order of the phases, and `runs`:

```rust
pub(crate) fn run(&mut self, mut p: RunParams) -> Result<TerminalInfo, RpcError> {
    check::options(&p)?;
    let account = self.account(&mut p)?;
    let recipe = p.warm.then(|| recipe(&p));
    if p.acp.is_some() {
        launch::bridge(&mut p, &self.socket, &self.path, &self.providers)?;
    }
    check::start(&p)?;
    let name = self.name(&mut p)?;
    if let Some(spare) = recipe.and_then(|r| self.spares().find(|e| e.ready(&r))) {
        let spare = spare.info.name.clone();
        return self.take(&spare, name, p.labels, p.parent);
    }
    let mut env = self.env(&p, &name, account)?;
    let sandboxed = self.wrapped(&name, &mut p, &mut env)?;
    let term = spawn::start(&p, &name, &env)?;
    let info = info::running(p, name, &term, sandboxed);
    self.started(info.clone(), term);
    if let Some(cleared) = env.cleared {
        self.events.emit(&info, cleared);
    }
    Ok(self.saved(info))
}

pub(super) struct Env {
    pub vars: Vec<(String, String)>,
    pub unset: Vec<String>,
    pub cleared: Option<EventKind>,
}
```

| file | holds |
|---|---|
| `check.rs` | `options` (what a caller may not combine: warm, model, effort) and `start` (cmd, cwd, sizes, labels, MCP servers) |
| `account.rs` | `Registry::account`: the named or picked account and what it injects |
| `name.rs` | the parent check, the name given or the first free `tN` |
| `env.rs` | `Env`; the run's variables, the account's over them, the stale lock cleared |
| `sandbox.rs` | `wrapped`, `sandbox` |
| `spawn.rs` | `size`, `command`, `spawn`, `start` |
| `info.rs` | the `TerminalInfo` of a started run, `started` |

## File maps (slices 0, 2, 5, 6)

Each `mod.rs` holds the `mod` lines and `pub use <module>::*`, so every public path stays. A test moves with the
code it tests.

| folder | file | holds |
|---|---|---|
| `shed-proto/src/accounts/` | `record.rs` | what a record says about accounts: `StatusRead`, `UsageProbe`, `WindowRead`, `BalanceProbe`, `TokenSetup`, `RemoteLogin`, `LoginAnswer`, `ProxyRecord`, `CredentialsRecord` |
| | `account.rs` | `Account`, `AccountState`, `Drift`, `TokenInfo`, `Status`, `Usage`, `Window`, `Balance` |
| | `money.rs` | `Price`, `Money`, `Cost`, `Spend`, `SpendSource` |
| | `calls.rs` | the methods' params and results: `AccountAdd`, `AccountName`, `AccountUse`, `AccountMoves`, `Login`, `AccountLogin`, `AccountAnswer`, … |
| | `proxy.rs` | `ProxyKey`, `KeyState`, `KeyId`, `Relay` |
| | `read.rs` | `read_status`, `read_usage`, `read_balance`, `when` and the date helpers |
| `shed-proto/src/terminal/` | `run.rs` | `RunParams`, `Policy`, `Parent` |
| | `io.rs` | `LsParams`, `Target`, `ReadParams`, `Cursor`, `ReadResult`, `Logged`, `SendParams`, `KeysParams`, `ResizeParams` |
| | `wait.rs` | `WaitParams`, `Children`, `WaitOutcome`, `WaitResult` |
| | `info.rs` | `TerminalInfo`, `State`, `Reported`, `StateParams`, `Resources` |
| `shed-accounts/src/store/` | `mod.rs` | `Store`, its paths, `folder`, `add`, `save_token`, `remove` |
| | `reading.rs` | `Reading` and its file: `keep`, `reading`, `reject`, `prefer` |
| | `account.rs` | `Store::account`, `ls`, the line, `setup` |
| | `spend.rs` | `spent`, `fell`, `total` |
| `shed-accounts/src/check/` | `mod.rs` | `command`, `run`, `logout`, the limits |
| | `status.rs`, `usage.rs`, `balance.rs`, `drift.rs`, `limit.rs` | one probe each |
| `shed-server/src/accounts/` | `mod.rs` | `open`, `store`, `records`, `listed`, `shown`, `login_running` |
| | `login.rs` | `login`, the remote link, `answer`, the callback |
| | `spend.rs` | `spent` and its helpers |
| | `beat.rs` | `beat`, `limited`, the probe in flight |
| `shed-server/src/lane/` | `mod.rs` | `Lane`, `new`, state and output, `drive` |
| | `driver.rs` | `Driver`, `Heard`, `Tool`, `Ask`, `Stop`, `Start`, `Opened` |
| | `input.rs` | `Lane::input` |
| | `hear.rs` | `hear`, `turn_end`, `tool`, `session`, `ask` |
| | `account.rs` | `pick`, `limited`, `moving`, `switched`, `Switch` |
| | `judge.rs` | `Judge` and its verdict |
| | `bridge.rs` | `bridge`, `bridged`, `run`, `Launch`, `stop`, `echo`, the hibernate delay |
| | `sessions.rs`, `transcript.rs`, `writer.rs` | as today |
| `shed-server/src/drivers/acp/` | `mod.rs` | `Acp` and its `Driver` |
| | `wire.rs` | `mcp_servers`, `redacted`, the session update, the handshake |
| | `run.rs` | `Launch`, `talk`, `run`, `connect`, `close` |
| | `tests/mod.rs` | the fake agent and the scripted lane |
| | `tests/watchdog.rs`, `limit.rs`, `permission.rs`, `judge.rs` | the tests, by topic |
| `docs/releases/` | `README.md` | the intro; frozen |
| | `workflow.md`, `main-runs.md`, `by-hand.md`, `secrets.md`, `client.md`, `install.md` | one topic each |
