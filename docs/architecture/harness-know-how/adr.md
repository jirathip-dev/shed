# ADR: per-harness know-how is data in the agent record, read by two functions (#676)

## Summary

Decision: what an app must know to set up a session on a harness becomes data in shed's agent record, in two new tables: one says how the harness is told (where the brief goes, how each built-in is switched off, how the personal setup is hidden, how it is made to ask), one says how its tool calls read. Two small functions on the record turn an app's wishes into the options to start the session with, plus the list of what the harness could not be told, and turn a tool call into its class. No harness is named in code, so a host file can correct a record the same day.
Slices: (1) the two tables, their types and the two functions, with the records of Claude, Codex and Antigravity and tests that pin today's exact options; (2) the wire: older apps keep getting records they can parse, and a new app on an older shed still gets the new tables; (3) the next crates.io release of the four crates. cooee and drover then move onto the records in their own repos.
Open questions: none.

**Status:** proposed by the architect lane, 2026-12-07. Read on shed `5a2a9138`, cooee staging `91f2bb0d6` and
drover staging `2f23e5619`. How the callers read, the shapes, the three records, the boundaries and the slices:
[README.md](README.md).

## The question

cooee sets up a persona session per harness in code: `cooee-core/src/provider.rs` (327 lines), the modules
`providers/claude.rs`, `codex.rs` and `antigravity.rs` (230 lines) and the plain tool-call reading in
`action.rs` (136 lines). drover holds a second copy of part of it (`core/src/providers/claude.rs`,
`acp_meta`). shed already holds every other fact about an agent as a record. Where does this know-how live in
shed, in what form, and how does it reach the apps?

## What the code forces

1. **shed names no harness in code.** `.drover/arch.toml` bans the harness names in `crates/*/src/**` (#64:
   "agent specifics are data in `crates/shed-catalog/providers/<name>/`"). The record is TOML in part files,
   joined by `shed-catalog`'s build script; a host file overrides it key by key at the next lane start.
2. **The record type is `shed-proto`'s `Provider`**, generated from one file per key in
   `crates/shed-proto/record/`, with its readers beside it (`pick`, `limit_hit`, `tokens`, `auth_failure`).
   `agents` serves it whole; `Catalog::served` is how an app reads the host's records.
3. **An app can pass a session four things** through `run`: `meta` (sent as ACP `_meta`), the adapter's
   environment, its arguments and MCP servers. Every switch the three cooee modules set is in `meta` or the
   environment; none uses arguments or files.
4. **cooee's three modules differ only in data**: which address the brief goes to, which tool names or flags
   switch a built-in, which constants hide the personal setup or make it ask, which gaps remain, how an MCP
   call is titled. The control flow is the same in all three.
5. **`Provider` refuses unknown keys** (`deny_unknown_fields`, `crates/shed-proto/build.rs:337`) and
   `shed-client`'s `agents` call is typed. A client built before a key exists cannot parse an answer that
   carries it. The protocol gate (`scripts/protocol.py`) does not see this: it lets any addition through.
6. **drover takes `shed-client` only**, and shed updates itself apart from the apps, so either side may be the
   newer one.

## Options

| | Shape | For | Against |
|---|---|---|---|
| A | Move cooee's trait and its three modules into `shed-catalog` as Rust, one module per harness | A straight move; anything can be expressed | Breaks the #64 rule or needs a new `providers/` exception; a fix needs a release of shed and a rebuild of every app; a host file cannot correct it; `agents` cannot serve it, so a host's override never reaches an app |
| B | **Two tables in the record, read by two generic functions on `Provider`** | Fits how every other fact is held; a host file fixes it at once; served by `agents`; drover gets it with no new crate; a harness cannot be given both a switch and a gap | A small fixed vocabulary: a harness that needs a new kind of switch needs a code change once |
| C | The server applies it: `run` takes the wishes and sets `meta` and the environment itself | Non-Rust callers get it; always the host's records | A new protocol surface and a second owner of `meta`; the app still needs the gaps and the brief's channel back before it starts; nothing asks for it yet |
| D | Leave it in cooee, publish cooee's module as a crate | No shed change | The issue's rule: shed is where the agent lives; drover would depend on cooee |

## Decision

**B.** The record gets `[session]` and `[calls]`; `Provider::session(&Want) -> Setup` and
`Provider::class(&Call) -> Action` read them. The shapes and the three records are in
[README.md](README.md#the-shapes).

- **The vocabulary is what the three harnesses use, no more.** Addresses reach `_meta` and the adapter's
  environment (a plain variable or a path in a JSON one). A built-in is switched by tool names in a kept or
  dropped list, by a boolean flag, together with another built-in, or is absent. cooee's unused `args` and
  `files` do not move.
- **Gaps are derived, not listed twice.** No `hide` table is the personal-setup gap; a built-in with no
  entry stays on; `ask.silent` and `ask.silent_with` name the classes it acts on unasked. A record with no
  `[session]` yields every gap, which is today's `Plain`.
- **A want names only what the app asks for** (`brief`, `off`, `hide`, `ask`), so drover can ask for `hide`
  alone and get exactly its `acp_meta`.
- **The functions live in `shed-proto`, beside `pick`.** The record type and its readers are there already,
  and an app that has an `AgentInfo` can call them without `shed-catalog`.
- **`[execute]` stays its own key.** It is on the wire already; `class` reads it for a `Run` action's command
  and folder.

### The six points, per harness

Evidence for each cell is cooee's `docs/architecture/provider-contract/capabilities.md`; the records carry
over what cooee's modules set today, unchanged.

| | Claude Code | Codex | Antigravity |
|---|---|---|---|
| 1. Brief | system prompt: `_meta.systemPrompt.append`, dynamic sections moved out | system: `developer_instructions` in `CODEX_CONFIG` | system prompt: `_meta.antigravity.systemPrompt.append` |
| 2. Built-ins off | by tool names in the kept list `claudeCode.options.tools`: web, sub-agents, skills; memory by the setting `autoMemoryEnabled`; browser has no tool in the list | by flags in `CODEX_CONFIG`: `tools.web_search`, `features.multi_agent`, `features.memories`, `skills.bundled.enabled`; no browser | by tool names in the dropped list `antigravity.disabledTools`: web, sub-agents; the browser goes with sub-agents |
| 3. Personal setup hidden | `settingSources` project and local, `strictMcpConfig`, `claudeMdExcludes` for the global file and rules | no switch | no switch |
| 4. Ask before every action | `permissions`: default mode, auto and bypass modes disabled, an `ask` rule per tool still on | `approval_policy` on-request and `INITIAL_AGENT_MODE` read-only | its default mode; nothing to set |
| 5. Gaps | none | personal setup; acts unasked on read, search and sandboxed run | personal setup; memory and skills stay on; acts unasked on read and search, and on fetch while web is on |
| 6. Tool-call classes | ACP's kind; MCP by title `mcp__<server>__<tool>` | ACP's kind; MCP by title `mcp.<server>.<tool>`; a command is the call's title | ACP's kind; MCP calls are not told apart |

A harness with no switch for the personal setup still runs clean on a named shed account, whose folder holds
no setup (`ACCOUNT_SETUP`). Dropping the gap there is the caller's line, as in cooee today.

### A second user: drover

drover shares the records. It reads them from the host's shed (`agents`, which it can already call) and uses:

- `session(&Want { hide: true, .. })` in place of `Claude::acp_meta` (the same three options);
- `session.settings`, the place its lane profile's settings object goes, which cooee's profile reads as
  `Spec.settings` today;
- keys that exist already and that its module repeats: `pick` for the model and effort (`acp_env`),
  `token_var`, `status` and `login`, `[sandbox]`, `session_files`, `efforts`.

It keeps what is its product: what `drover profiles sync` writes (the settings file with its hook and status
line, the role prompt, the usage doc), the lane's own environment and its hook dialect. The hook dialect (event
names, the deny and rewrite answers) is per-harness too, but it is none of the six points and only drover
speaks it; it does not move here.

### Where the code lives

| From cooee-core | To |
|---|---|
| `Want`, `Setup`, `Channel`, `Gap`, `Builtin` (the types, not their words) | `shed-proto`, `src/agents/session.rs` |
| `providers/claude.rs`, `codex.rs`, `antigravity.rs`: `session`, `action`, `risky`, `Spec.settings` | the three records' `session.toml` and `calls.toml` in `shed-catalog` |
| `Kind`, `Call`, `Action`, `Action::plain`, `Action::tool` | `shed-proto`, `src/agents/calls.rs` (`Class`, `Call`, `Action`, `Provider::class`) |

Stays in cooee: `Gap::words`, `Builtin::words` and `Kind::verb` (every sentence); the permission modes
(`Asks`), what counts as risky and the rule that a harness without `calls.subjects` asks for everything; which
built-ins a persona turns off; dropping the personal-setup gap on a named account; `Spec.cheapest` and the
`[[providers]]` rows; merging a profile's settings at `session.settings`; self-update. Stays in drover: as
above. Nothing in the two tables is a sentence or a rule about a product.

### Shipping

1. The two keys land in `shed-proto` and the three records in `shed-catalog`. Both are published crates after
   #673, at one shared version with `shed-client` and `shed-skills`. A new public field on `Provider` is a
   breaking change of the Rust API before 1.0, so the four crates go to the next minor version together; an app
   takes it with one version line and reads `record.session` and `record.calls`.
2. `PROTOCOL` goes to 7. For a client that said 6 or lower the server leaves `session` and `calls` out of each
   record in `agents`, at the server that answered the client's hello, a far machine's answer included. This is
   the existing rule that an older client is answered in its own shapes, and it keeps every app built on the
   crates of #673 or earlier working against a newer shed.
3. `Catalog::served` gives a record that came without the two tables those of its own built-in record of the
   same agent, so a new app on an older shed sets its sessions up as before.
4. A host file's `[session]` or `[calls]` replaces the built-in table whole, like `[execute]`, and reaches
   every app that reads the served records.

## Consequences

- An app sets up a session on any of the three harnesses with one call and no harness name; a fourth harness
  is two part files, or a host file, when the vocabulary covers it.
- cooee deletes its three modules and its copies of the types (about 400 lines) and keeps its words and rules;
  the tests of slice 1 pin the options it sends today, so its sessions start as before.
- A wrong record is fixed on a host at once and in the next release for everyone. cooee's nightly run against
  the real harnesses stays the proof of the cells its table marks unproven; shed's tests prove only that the
  records produce the options.
- The vocabulary is small on purpose. A harness that needs arguments, a file or a new kind of switch needs a
  new `Addr` or `Switch` variant: a code change in `shed-proto`, a minor version and a protocol raise.
- Every later record key repeats step 2 (raise the protocol, leave the key out below it) for as long as the
  record refuses unknown keys. Reading a served record leniently would end that, and it changes every record
  type; it is not done here.
- `shed-proto` grows by about 260 lines of types and pure functions. It still uses no workspace crate.

## `.drover/arch.toml`

No new line. The change adds files only to folders that are collected already: `crates/shed-proto/record`
(`*.md`), `crates/shed-proto/src/agents` (`*.rs`), `crates/shed-catalog/providers` (`*/*.toml`) and
`crates/shed-catalog/tests/records`. The generated files it touches (`docs/acp/record-keys.md`,
`docs/shed.openrpc.json`, `docs/protocol.md`) are in `generated` and are rewritten by `just generate`.
