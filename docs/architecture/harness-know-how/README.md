# Harness know-how in the agent records (#676)

## Summary

Decision: what an app must know to set up a session on a harness becomes data in shed's agent record, in two new tables: one says how the harness is told (where the brief goes, how each built-in is switched off, how the personal setup is hidden, how it is made to ask), one says how its tool calls read. Two small functions on the record turn an app's wishes into the options to start the session with, plus the list of what the harness could not be told, and turn a tool call into its class. No harness is named in code, so a host file can correct a record the same day.
Slices: (1) the two tables, their types and the two functions, with the records of Claude, Codex and Antigravity and tests that pin today's exact options; (2) the wire: older apps keep getting records they can parse, and a new app on an older shed still gets the new tables; (3) the next crates.io release of the four crates. cooee and drover then move onto the records in their own repos.
Open questions: none.

The question, the options and the consequences: [adr.md](adr.md). Read on shed `5a2a9138`, cooee staging
`91f2bb0d6` (`crates/cooee-core/src/provider.rs`, `providers/`, `action.rs`) and drover staging `2f23e5619`
(`crates/core/src/providers/`).

## How it reads

### An app that sets up a session (cooee's persona)

```rust
let record = catalog.by_id(&persona.agent).cloned().unwrap_or_default();
let want = Want { brief: Some(&brief), off: Some(&off), hide: true, ask: true };
let setup = record.session(&want);

launch.meta = setup.meta;
launch.env.extend(setup.env);
launch.policy = Some("ask".to_owned());
let first_prompt = match setup.brief {
    Channel::System => None,
    Channel::FirstPrompt => Some(brief),
};
let lines = setup.gaps.iter().map(|gap| words(*gap));
```

`catalog` is `Catalog::served(&shed.agents()?)`, else `Catalog::built_in()`, as today. A record with no
`[session]` table, or no record at all (`Provider::default()`), sets nothing, leaves the brief for the first
prompt and returns every gap the want can have. `words` is the app's own function: shed returns `Gap` values,
never a sentence.

### An app that reads a tool call

```rust
let call = Call {
    title: &event.title,
    kind: event.kind.as_deref(),
    locations: &event.locations,
    raw_input: event.raw_input.as_ref(),
};
let action = record.class(&call);
```

For Claude's `mcp__github__create_issue` that is
`Action { class: Class::Tool, subject: "github/create_issue", folder: None }`; for an `execute` call it is
`Class::Run` with the command (by the record's `[execute]` keys) and its folder. Whether a caller may tell a
risky action from a safe one is `record.calls.subjects`.

### An app that only hides the personal setup (drover's lanes)

```rust
let record = agents.iter().find(|a| a.id == acp).and_then(|a| a.provider.clone()).unwrap_or_default();
let meta = record.session(&Want { hide: true, ..Want::default() }).meta;
let picked = record.pick(DriverKind::Acp, model, effort)?;
```

drover takes only `shed-client`; both functions are on the record type, so it needs no new crate.

### The owner, when a harness renames a tool

A file `<config>/providers/claude.toml` with its own `[session]` table replaces the built-in one at the next
lane start, with no rebuild of shed or of any app that reads the served records.

## The shapes

New in `shed-proto`, beside `Provider::pick`. Every record type derives what the others do (`Serialize`,
`Deserialize`, `JsonSchema` under `schema`) and refuses unknown keys. `Provider` gets two keys, each left out
of its JSON when unset: `session: Option<Session>` and `calls: Option<Calls>`.

```rust
pub struct Session {
    pub brief: Option<Brief>,
    pub hide: Option<Hide>,
    pub tools: Option<ToolList>,
    pub builtins: BTreeMap<Builtin, Switch>,
    pub ask: Option<Ask>,
    pub settings: Option<Addr>,
}

pub struct Brief { pub at: Addr, pub set: BTreeMap<Addr, Value> }
pub struct Hide { pub set: BTreeMap<Addr, Value> }
pub struct ToolList { pub at: Addr, pub list: Listed, pub always: Vec<String> }
pub enum Listed { Kept, Dropped }

pub enum Builtin { Web, Browser, Memory, SubAgents, Skills }
pub enum Switch { Tools(Vec<String>), Flag(Addr), With(Builtin), Absent }

pub struct Ask {
    pub set: BTreeMap<Addr, Value>,
    pub list: Option<AskList>,
    pub silent: Vec<Class>,
    pub silent_with: BTreeMap<Builtin, Vec<Class>>,
}
pub struct AskList { pub at: Addr, pub tools: Vec<String> }

pub enum Addr { Meta(Vec<String>), Env { var: String, path: Vec<String> } }

pub struct Calls { pub mcp: Option<McpTitle>, pub run_title: bool, pub subjects: bool }
pub struct McpTitle { pub before: String, pub between: String }
pub enum Class { Read, Edit, Run, Search, Fetch, Tool, Other }
```

What an app passes and gets back; these are not record keys and never go on the wire:

```rust
pub struct Want<'a> {
    pub brief: Option<&'a str>,
    pub off: Option<&'a [Builtin]>,
    pub hide: bool,
    pub ask: bool,
}

pub struct Setup {
    pub meta: Option<Value>,
    pub env: Vec<(String, String)>,
    pub brief: Channel,
    pub gaps: Vec<Gap>,
}
pub enum Channel { System, FirstPrompt }
pub enum Gap { PersonalSetup, StillOn(Builtin), Silent(Class) }

pub struct Call<'a> {
    pub title: &'a str,
    pub kind: Option<&'a str>,
    pub locations: &'a [PathBuf],
    pub raw_input: Option<&'a Value>,
}
pub struct Action { pub class: Class, pub subject: String, pub folder: Option<String> }

impl Provider {
    pub fn session(&self, want: &Want) -> Setup;
    pub fn class(&self, call: &Call) -> Action;
}
```

### What each part means

- **`Addr`** is where one value goes, written as a dotted string: `meta.a.b` is the path `a.b` in the session's
  ACP `_meta`; `env.VAR` is a variable of the adapter; `env.VAR.a.b` is the path `a.b` in a JSON object that
  variable carries. It is parsed when the record loads, so a bad address never reaches `session`.
- **`Brief`**: the brief's text goes to `at`, with the constants in `set`. No `brief`: `Channel::FirstPrompt`.
- **`Hide`**: the constants that hide the user's global instructions, settings and MCP servers. No `hide`:
  `Gap::PersonalSetup`.
- **`ToolList`** and **`Switch`**: `off: Some(list)` states every built-in, those listed off and the others on;
  `off: None` leaves the harness's built-ins alone. A `Tools` built-in is switched through the tool list: with
  `Kept` the list is `always` plus the tools of each built-in that stays on, with `Dropped` it is the tools of
  each built-in turned off. A `Flag` gets `true` or `false` at its address. `With(other)` goes off only when
  `other` does. `Absent`: the harness has none. A built-in with no entry cannot be switched: `Gap::StillOn`.
- **`Ask`**: the constants that make the harness ask, and `list`, the tools it must be told to ask for one by
  one (those still on). `silent` are the classes it acts on without asking whatever it is told, `silent_with`
  those it acts on unasked while that built-in stays on; each is a `Gap::Silent`. No `ask` table: every class
  is silent.
- **`settings`**: where an app's own settings object is merged (cooee's profile guard, drover's lane profile).
  The app merges it; `session` only names the place.
- **`Calls`**: `mcp` is the title of an MCP tool call, written `mcp__{server}__{tool}` in the record and kept
  as the text before the server and between the two. `run_title` says an execute call's command is its title.
  `subjects` says its calls name their path, command or URL reliably enough to judge one. The class comes from
  ACP's kind: `read`; `edit`, `delete` and `move` are `Edit`; `execute` is `Run`; `search`; `fetch`; a title
  that matches `mcp` is `Tool`; anything else `Other`.

A want asks only for what it names: `hide: false` returns no `PersonalSetup`, `off: None` no `StillOn`,
`ask: false` no `Silent`.

## The three records

One part file per table in the agent's folder, joined by the build script like the other parts.

`crates/shed-catalog/providers/claude/session.toml`:

```toml
[session]
settings = "meta.claudeCode.options.settings"

[session.brief]
at = "meta.systemPrompt.append"
set = { "meta.systemPrompt.excludeDynamicSections" = true }

[session.hide.set]
"meta.claudeCode.options.settingSources" = ["project", "local"]
"meta.claudeCode.options.strictMcpConfig" = true
"meta.claudeCode.options.settings.claudeMdExcludes" = ["{/Users/*,/home/*,/root}/.claude/{CLAUDE.md,rules/**}"]

[session.tools]
at = "meta.claudeCode.options.tools"
list = "kept"
always = ["Read", "Write", "Edit", "NotebookEdit", "Glob", "Grep", "Bash", "TaskStop", "TodoWrite",
          "TaskCreate", "TaskGet", "TaskUpdate", "TaskList"]

[session.builtins]
web = { tools = ["WebSearch", "WebFetch"] }
sub_agents = { tools = ["Agent", "Workflow"] }
skills = { tools = ["Skill"] }
browser = { tools = [] }
memory = { flag = "meta.claudeCode.options.settings.autoMemoryEnabled" }

[session.ask.set]
"meta.claudeCode.options.settings.permissions.defaultMode" = "default"
"meta.claudeCode.options.settings.permissions.disableAutoMode" = "disable"
"meta.claudeCode.options.settings.permissions.disableBypassPermissionsMode" = "disable"

[session.ask.list]
at = "meta.claudeCode.options.settings.permissions.ask"
tools = ["Read", "Glob", "Grep", "Bash", "Write", "Edit", "NotebookEdit", "WebSearch", "WebFetch"]
```

`claude/calls.toml`:

```toml
[calls]
mcp = "mcp__{server}__{tool}"
subjects = true
```

`codex/session.toml` and `codex/calls.toml`:

```toml
[session.brief]
at = "env.CODEX_CONFIG.developer_instructions"

[session.builtins]
web = { flag = "env.CODEX_CONFIG.tools.web_search" }
sub_agents = { flag = "env.CODEX_CONFIG.features.multi_agent" }
memory = { flag = "env.CODEX_CONFIG.features.memories" }
skills = { flag = "env.CODEX_CONFIG.skills.bundled.enabled" }
browser = "absent"

[session.ask]
silent = ["read", "search", "run"]

[session.ask.set]
"env.CODEX_CONFIG.approval_policy" = "on-request"
"env.INITIAL_AGENT_MODE" = "read-only"
```

```toml
[calls]
mcp = "mcp.{server}.{tool}"
run_title = true
subjects = true
```

`antigravity-acp/session.toml` and `antigravity-acp/calls.toml`:

```toml
[session.brief]
at = "meta.antigravity.systemPrompt.append"

[session.tools]
at = "meta.antigravity.disabledTools"
list = "dropped"

[session.builtins]
web = { tools = ["search_web", "read_url_content"] }
sub_agents = { tools = ["invoke_subagent", "run_workflow"] }
browser = { with = "sub_agents" }

[session.ask]
silent = ["read", "search"]
silent_with = { web = ["fetch"] }
```

```toml
[calls]
subjects = true
```

Codex and Antigravity have no `hide`; Antigravity has no entry for memory or skills and no `mcp` title. Each
absence is the gap, so a record cannot claim a switch and a gap for the same thing.

## Boundaries

```
cooee, drover, any app
   │  Want, Call                      Setup, Action
   ▼
shed-catalog   Catalog::{built_in, load, served, over}      the records' text: providers/<agent>/*.toml
   │
   ▼
shed-proto     Provider::{session, class}, the types above   record/session.md, record/calls.md
```

- `shed-proto` holds the types and the two functions; it uses no other crate of the workspace, starts nothing
  and reads no file. Its code names no harness: the ban on agent names in `crates/*/src/**` stands unchanged.
- `shed-catalog` holds the three records' part files and the load checks: `Catalog::put` refuses a record
  whose `With` names a built-in with no switch of its own, whose `Tools` switch has no `[session.tools]`,
  whose plain `env.VAR` value is not a string, or where one variable is both plain and an object.
- `shed-server` serves the records through `agents` as it does today and calls neither function. It only
  leaves the two keys out for an older client (below).
- An app calls `Catalog` and the two functions. It never writes a harness's option name, and shed never holds
  an app's sentence, permission mode or product default.

## State

There is none to chart: `session` and `class` are pure functions of a record and their argument, and a record
changes only when its files do. What varies is which side is newer:

| The app's crates | The server | What the app reads |
|---|---|---|
| before this change (protocol 6 or lower) | new (7) | records without `session` and `calls`: they parse as before, and the app's own code still sets up the session |
| new | before this change | no such keys served; `Catalog::served` takes both from its own built-in record of the same agent |
| new | new | the served tables, a host file's override in force |

## Slices

1. **The tables and the functions** (`shed-proto` about +260 source lines, `shed-catalog` about +40 and six
   part files): `record/session.md`, `record/calls.md`, `src/agents/session.rs`, `src/agents/calls.rs`, the
   load checks, and `crates/shed-catalog/tests/records/session.rs` and `calls.rs`. The tests pin, for each of
   the three records, the exact `_meta` and environment cooee's modules produce today for its real wants, each
   gap list, and each tool-call reading in `cooee-core/src/action/tests.rs` and the three modules.
2. **The wire** (`shed-server` and `shed-catalog`, about +30): `PROTOCOL` 7; `agents` leaves `session` and
   `calls` out of each record for a client below 7; `Catalog::served` fills them from the built-in record when
   the server sent none. `just generate` rewrites `docs/acp/record-keys.md`, `docs/shed.openrpc.json` and
   `docs/protocol.md`; one new page, `docs/acp/session-setup.md`, explains the two tables.
3. **The release**: the four published crates go to the next minor version together, with the changelog line.
   The tag and the publish are the owner's, as in #673.

One PR for slices 1 and 2, in that order; slice 3 with the next release. After the crates are out: one issue in
cooee (its three provider modules and its copy of the types go, its sentences and rules stay) and one in drover.
