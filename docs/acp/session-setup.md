# Session setup

An agent record's `[session]` and `[calls]` tables hold what an app must know to set up a session on that
harness and to read its tool calls. An app never writes a harness's option name: it asks the record.
The decision and its options: [docs/architecture/harness-know-how/](../architecture/harness-know-how/adr.md).

## Reading them

```rust
let record = catalog.by_id(&agent).cloned().unwrap_or_default();
let setup = record.session(&Want { brief: Some(&brief), off: Some(&off), hide: true, ask: true });
// setup.meta: the session's ACP `_meta`; setup.env: the adapter's variables;
// setup.brief: Channel::System (sent) or Channel::FirstPrompt (the app sends it first);
// setup.gaps: what the harness could not be told, as data: the app words it.
let action = record.class(&Call { title, kind, locations, raw_input });
```

A want asks only for what it names: `hide: false` reports no `PersonalSetup`, `off: None` leaves the built-ins
as they are and reports no `StillOn`, `ask: false` no `Silent`. A record with no `[session]` sets nothing,
leaves the brief for the first prompt and reports every gap the want can have.

## Addresses

A value's place is a dotted string: `meta.a.b` is the path `a.b` in `_meta`, `env.VAR` a variable of the
adapter, `env.VAR.a.b` the path `a.b` in the JSON object the variable carries. A plain variable takes text
only, and one variable is never both plain and an object; a record that breaks either is refused.

## `[session]`

| Key | Meaning | Absent |
|---|---|---|
| `brief` | `at`: where the brief's text goes; `set`: constants set with it | the brief is the first prompt |
| `hide.set` | constants that hide the user's global instructions, settings and MCP servers | gap `PersonalSetup` |
| `tools` | the tool list `tools` switches go through: `at`, `list` (`kept` or `dropped`), `always` (a kept list's fixed tools) | |
| `builtins.<b>` | `{ tools = [...] }` by tool names, `{ flag = "<addr>" }` a boolean true when on, `{ with = "<b>" }` off only when that one is, `"absent"` the harness has none | gap `StillOn(b)` when asked off |
| `ask` | `set`: constants that make it ask; `list`: `at` and the `tools` it is told one by one to ask for (those of a built-in turned off are left out); `silent`: classes it acts on unasked anyway; `silent_with`: classes it acts on unasked while that built-in stays on | every class `Silent` |
| `settings` | where an app merges its own settings object | |

Built-ins: `web`, `browser`, `memory`, `sub_agents`, `skills`. Classes: `read`, `edit`, `run`, `search`,
`fetch`, `tool`, `other`.

## `[calls]`

| Key | Meaning |
|---|---|
| `mcp` | an MCP call's title, as `<before>{server}<between>{tool}`: such a call is class `tool`, subject `server/tool` |
| `run_title` | an execute call's command is its title |
| `subjects` | its calls name their path, command or URL reliably enough to judge one |

Otherwise the class is ACP's kind (`edit`, `delete` and `move` are `edit`; `execute` is `run`), the subject its
first location, its command (by the record's `[execute]` keys), its URL, else its title. A `run` call's `folder` is
the folder it runs in, by the record's `[execute]` `cwd_keys`, when the call names one.

## Old and new

A server leaves `session` and `calls` out of `agents` for a client before protocol 7, so an app built on older
crates still parses the records. `Catalog::served` gives a record served without them the tables of its own
built-in record, so a new app on an older server sets up sessions the same way. A host file's `[session]` or
`[calls]` replaces the built-in table whole. `limit_errors` goes the same way for a client before protocol 14; a later
one gets the host's own list, an empty one too.
