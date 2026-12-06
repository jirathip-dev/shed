# Shapes: the new rows, the test and doc folders, and what changed in the file maps (#491)

Formats and sketches for [adr.md](adr.md). Rust here shows shape, not final code; `…` stands for what stays as it
is today. The collector is `build/collect.rs`, as in #246. A record key, the script class, an example, a client
call, a record's parts and `Registry::run` are as
[the shapes of 2026-11-23](../hotspots-2026-11-23/shapes.md) have them.

## An event kind (slice 1)

`crates/shed-proto/src/events/server/<kind>.rs` for a kind the server emits,
`crates/shed-proto/src/events/acp/<kind>.rs` for one the bridge emits. The stem is the variant's name in snake
case. The file is one variant, exactly as it stands in `EventKind` today, inside `enum Kind { … }`:

```rust
enum Kind {
    /// The process tree passed its memory limit.
    #[serde(rename = "mem-limit")]
    MemLimit {
        /// The limit, in MB.
        limit_mb: u64,
        …
    },
}
```

A type outside std's prelude is written with its path (`Box<crate::Reported>`, `std::path::PathBuf`,
`serde_json::Value`), so the joined enum needs no import list. `shed-proto/build.rs` drops each file's first and
last line and writes `OUT_DIR/event_kinds.rs`, server kinds then ACP kinds, each in stem order:

```rust
/// What an [`Event`] reports; the `event` field names it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum EventKind {
    …
}

impl EventKind {
    /// One of the ACP events `emit` takes.
    #[must_use]
    pub fn is_acp(&self) -> bool {
        matches!(self, Self::ApprovalRequest { .. } | Self::Approved { .. } | … | Self::Usage { .. })
    }
}
```

`Self::Name { .. }` matches a variant of any shape, so the build needs only the names. The build fails, naming
the file, when it does not start with `enum Kind {` and end with `}`, or holds no variant named as its stem.
`events.rs` keeps `EventsParams`, `Event` (its doc no longer lists the kinds), `ApprovalOption` and one
`include!`. 20 files replace 20 variants: 9 under `server/` (`started`, `state`, `exited`, `killed`, `resources`,
`mem_limit`, `account`, `lock_cleared`, `labels`), 11 under `acp/`.

The gate, `.gatekeeper/gates/rows-fmt.toml`: `rustfmt --check --edition 2024 crates/shed-proto/src/events/*/*.rs`.
Slice 5 adds `crates/shed-client/src/calls/*.rs` to it.

## An account action (slice 6)

`crates/shed/src/cmd/account/<action>.rs`, a command's shape: `Args` and `run`. The stem is the action; `use_.rs`
is `shed account use`.

```rust
#[derive(clap::Args)]
pub struct Args {
    provider: String,
    name: String,
    #[arg(long, value_name = "YYYY-MM-DD", required_unless_present = "clear_ends")]
    ends: Option<String>,
    #[arg(long, conflicts_with = "ends")]
    clear_ends: bool,
}

pub fn run(cx: &Cx<'_>, args: Args) -> anyhow::Result<ExitCode> {
    let shed = cx.server.connect(None)?;
    let set = AccountSet { provider: args.provider, name: args.name, ends: args.ends };
    crate::account::shown(cx, &shed.account_set(&set)?)
}
```

`crates/shed/build.rs` writes `OUT_DIR/account.rs` with the function that writes `cmd.rs`, given the folder and
the enum's name:

```rust
#[path = "…/cmd/account/add.rs"]
mod add;
…
#[derive(clap::Subcommand)]
enum Action {
    Add(add::Args),
    …
    Use(use_::Args),
}

fn act(cx: &crate::cx::Cx<'_>, action: Action) -> anyhow::Result<ExitCode> {
    match action {
        Action::Add(a) => add::run(cx, a),
        …
    }
}
```

`cmd/account.rs` is then the group and nothing per action:

```rust
include!(concat!(env!("OUT_DIR"), "/account.rs"));

pub const ON: On = On::No;

#[derive(clap::Args)]
pub struct Args {
    #[command(subcommand)]
    action: Action,
}

pub fn run(cx: &Cx<'_>, args: Args) -> anyhow::Result<ExitCode> {
    act(cx, args.action)
}
```

Eight rows: `add`, `answer`, `login` (with the two loops that wait on a login terminal), `ls`, `rm`, `set`,
`status`, `use_`. `crates/shed/src/account.rs` holds `table`, its test, and `shown` (print one account as `ls`
prints it).

## What an event does to its terminal (slice 9)

`crates/shed-server/src/registry/emit.rs`:

```rust
pub(crate) fn emit(&mut self, mut p: EmitParams) -> Result<(), RpcError> {
    accepted(&p.kind)?;
    p.name = self.named(&p.name);
    self.live(&p.name)?;
    let entry = self.entries.get_mut(&p.name).ok_or_else(|| not_found(&p.name))?;
    let noted = note(entry, &mut p, shed_core::clock::now());
    self.events.emit_as(&entry.info, p.kind, p.replay);
    if let Some(after) = noted.after {
        self.after(after);
    }
    if noted.save {
        self.save();
    }
    Ok(())
}

#[derive(Default)]
struct Noted {
    save: bool,
    after: Option<After>,
}

enum After {
    Timed { agent: String, ready_ms: u64, first_token_ms: u64 },
    Spent { on: (String, String), was: Option<AcpUsage>, now: AcpUsage },
    Quota { on: (String, String), usage: Usage },
}

fn note(entry: &mut Entry, p: &mut EmitParams, now: Instant) -> Noted {
    match &mut p.kind {
        EventKind::Session(s) => session(entry, s, p.replay, now),
        EventKind::Usage(u) => usage(entry, u, p.replay),
        EventKind::Text { .. } if !p.replay => text(entry, now),
        …
        _ => Noted::default(),
    }
}
```

One function per kind that changes the terminal's info (`session`, `reply`, `account`, `usage`, `quota`, `turn`,
`text`), each under 20 lines. `Registry::after` is the only place that writes timings, spend or a quota reading.
The two spend tests move here with it.

## Test folders (slice 0)

`crates/shed-catalog/tests/records/`, one test binary in place of `catalog.rs` and `accounts.rs`:

| file | holds |
|---|---|
| `main.rs` | the `mod` lines; `record`, `host`, `words`, `owned`, `keys`, `status`; shared ≤ 60 |
| `built_in.rs` | the list of built-in ids and their sources |
| `host_file.rs`, `app_row.rs` | a host file over a built-in record and a bad one skipped; an app's row over a served record |
| `pick.rs` | a model and an effort placed for the driver that runs |
| `probe.rs` | a probe loads no settings, hooks, MCP or session (the test the repo's `rules.md` names) |
| `status.rs`, `usage.rs`, `balance.rs` | the readers, from each record's own output |
| `stale_lock.rs`, `execute.rs`, `login_share.rs` | one key each, as today's tests |
| `limit.rs`, `setup.rs`, `token.rs`, `proxy.rs`, `config_dir.rs`, `env.rs` | the asserts of the three catch-all tests, cut by key |

A new key's test is a new file. An assert on an existing key goes in that key's file, whichever agent it is about.

`crates/shed/tests/script/`, the binary `script` as before:

| file | holds |
|---|---|
| `main.rs` | the guard program, `guard`, `hook`, `script`, `code`, `lines`, `start`, `raw`, `cli` |
| `guard.rs` | the six guard tests: refused without one, each failure, one process a run, the role, the acting list, the limit |
| `cancel.rs` | the deadline, a closed connection, a peer that only stops writing |
| `check.rs` | `--check`, and the methods from the protocol |
| `skill.rs` | the skill's examples are the goldens and run on a real server |
| `bench.rs` | `speed_report` and its rows |

## Docs (slice 0)

| today | after |
|---|---|
| `docs/accounts/usage.md` | `limits.md` (a reading, how long it stands, the `limited` state), `balance.md`, `spend.md` (month spend, daily usage) |
| `docs/accounts/login.md` | `drift.md`, `status-read.md` (reading the status; the reset-time forms `when` takes), `remote-login.md`, `redaction.md` |
| `docs/acp/provider-records.md` | stays, frozen: what a record is, its three layers (built in, the host's file, an app's row), a record on another's accounts |
| its "A persona's own config folder" | `docs/acp/persona-folders.md` |
| its `agents` list and timings paragraphs | `docs/acp/agents-list.md` |
| its key paragraph and `login.md`'s key table | `docs/acp/record-keys.md` |

`docs/acp/record-keys.md` is one table, a row per key of `Provider` in name order, a table key as `[usage]`:

```
| key | what it says |
|---|---|
| `auth_failures` | lines that mean the login is gone |
| `[balance]` | the balance probe: the API's `url`, the `auth` header, … |
```

In slice 0 the rows are the two lists' text, merged by hand. In slice 2 each row's text becomes the prose of
`crates/shed-proto/record/<key>.md` and the `protocol_doc` test writes the page back from the key files under
`SHED_BLESS`, as it writes `docs/protocol.md`; the page joins `generated`.

## What today's code adds to the file maps of 2026-11-23

Each `mod.rs` holds the `mod` lines and `pub use <module>::*`, so every public path stays. A test moves with the
code it tests. Only the differences are listed.

| folder | file | holds, beyond the map of 2026-11-23 |
|---|---|---|
| `shed-proto/src/agents/` | `record.rs` | `LoginShare`, `ExecuteKeys`, `StaleLock` |
| | `list.rs` | `AgentsInstall` |
| `shed-proto/src/accounts/` | `account.rs` | `AccountEnd`, `EndPhase`, `day_start`; shared ≤ 250, not 180 |
| | `calls.rs` | `AccountSet`, `UsageParams`, `UsageDay` |
| `shed-proto/src/terminal/` | `io.rs` | `UploadParams`, `Upload` |
| | `info.rs` | `LabelSetParams`, `SOURCE`; shared ≤ 200, not 180 |
| `shed-accounts/src/store/` | `reading.rs` | `Reading` stays the one type every fact adds a field to; shared ≤ 200 |
| | `days.rs` (new) | `Used`, `days`, `age` |
| | `ends.rs` (new) | `Ends`, `set_ends`, `ending` |
| | `auth.rs` (new) | `Unauthed`, `unauthed`, `signed_in` |
| `shed-accounts/src/check/` | `day.rs` (new) | `today`, `month`, `month_of` |
| `shed-server/src/accounts/` | `usage.rs` (was `spend.rs`) | `spent`, `quota` and their helpers |
| | `beat.rs` | `reported`, `warn_ending` |
| `shed-server/src/lane/` | `setting.rs` (new) | `set_model`, `set`, `relaunched` |
| | `stats.rs` (new) | `clock`, `count_turn`, `show_usage` |
| | `order.rs` | exists since #445, as it is |
| `shed-server/src/drivers/acp/` | `attach.rs` (new) | `attachment`, `mime`, `file_uri`, `base64`, the size caps |
| `shed-server/src/registry/run/` | `env.rs` | `clear_stale_lock` |
| `shed-catalog/providers/claude/` | `login_share.toml`, `execute.toml` (new) | `[login_share]`, `[execute]` |
| `shed-catalog/providers/antigravity-acp/` | `agent.toml`, `login.toml`, `env.toml`, `execute.toml` | the agent; `login`, `status`, `[remote_login]`, `[login_share]`; `[env]`; `[execute]` |

`drivers/launch.rs` is 100 lines since #445; its limit of 170 stays.
