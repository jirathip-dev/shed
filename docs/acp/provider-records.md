# Provider records

What shed knows about an agent is one TOML file, never code: `crates/shed-catalog/providers/<name>.toml`
is built in (the `shed-catalog` crate, which an app reads with no server: `Catalog::built_in`, `load`, `served` and `over`, an app's own row on top), and `<name>.toml` in `providers/` beside the config file (`~/.config/shed/providers/`, or
`~/Library/Application Support/shed/providers/` on macOS) overrides its keys one by one or adds an agent,
read each time a lane starts, so a changed banner needs no rebuild. Keys: `id` (the ACP agent id; a record without one takes its file's name), `agent`
(the agent program's own name), `name` and `icon` (what a client shows for the agent, over the registry's; `icon` is passed on as written: a URL, a data URI or a file path), `auth_failures`, `limit`, `resets`, `login`, `status` and `logout` (commands), `install` (the command that installs the program), `token_var` (the variable that carries a login token), `config_dir_var`, `settings_var`, `caller_var` and `caller` (with `caller = true` a lane's adapter or stream driver starts with `caller_var` set to `shed`, or to the record's `env` value for it, a run's own `--env` winning over both; off, shed sets nothing and the adapter's own value stands),
`models` (`[id, name]` pairs), `model_args` (`{model}` stands for the pick) or `model_env` (the variable that sets it), `effort_args` (`{effort}` stands for the level), `efforts`, the `[stream]` table's `model` and `effort` for the stream driver (`Provider::pick` places a model and an effort for the driver that runs), `[quota]` (`path`, the keys from a prompt response's `_meta` down to the turn's counters, and the `input`, `cache_read`, `cache_write` and `output` keys in it; see [Run one](run.md)) and `[cache]` (`plan` and `api`, the prompt cache's lifetime in seconds on each login, and `api_vars`, the variables that mean an API key; see [Prompt cache](prompt-cache.md)), `[capabilities]` (what a session of the agent can do where its driver does not say: each flag of a session's `capabilities` in [the protocol](../protocol.md#events), `true` or `false`, a flag left out unknown; a stream session takes them as they are, an ACP session's handshake overrides each it states) and `[execute]` (`command_keys` and `cwd_keys`, the `rawInput` keys of an `execute` tool call that carry its shell command and its working folder, in the order a client tries them; each list needs one key or more, none empty, and a user file's `[execute]` replaces both lists). A user file that is not TOML or not a record
is skipped, the built-in record staying in force, and `shed doctor` names it (`FAIL provider …`).

## A persona's own config folder

A caller (cooee) gives each persona its own config folder, so it never inherits the owner's settings, MCP
servers, connectors, `AGENTS.md`/`CLAUDE.md`, skills or plugins, yet signs in once. The record says how:
`config_dir_var` is the variable that points the agent at the persona's folder, `default_folder` the owner's
real one, and `[login_share]` the sign-in to take from it, paths relative to the config folder and nothing but
the sign-in:

| Key | Type | What the caller does |
|---|---|---|
| `link` | paths | symlinks each to the owner's (the agent rewrites it in place, so a token refresh reaches both) |
| `copy` | paths | copies each from the owner's (the agent replaces it whole, which would leave a link behind) |
| `keychain_token` | bool | on a host where `[credentials]` has `folder_hash` (macOS: the keychain item's name hashes the folder), no file carries the login: it runs the persona on the owner's setup token in `token_var` |

| Record | `config_dir_var` | `default_folder` | `[login_share]` |
|---|---|---|---|
| `claude` | `CLAUDE_CONFIG_DIR` | `~/.claude` | `link = [".credentials.json"]`, `keychain_token = true` |
| `codex` | `CODEX_HOME` | `~/.codex` | `link = ["auth.json"]` |
| `antigravity-acp` | `GEMINI_HOME` | `~/.gemini` | `link = ["antigravity-acp/acp_token.json"]` |
| `copilot-365` | none | none | none |

A record with no `config_dir_var` is an agent that cannot move its config folder (`copilot-365`: copilot-chat
names no variable and keeps its sign-in in the user's keychain). A caller gives its personas no folder of their
own and shares nothing: each runs on the owner's folder, sign-in and setup, and a caller that must keep a persona
apart from the owner's setup does not offer that agent for it.

A record whose `agent` is another record's runs on that record's accounts. The built-in `opencode` and `pi-acp`
records have `agent = "deepseek"`, so both run on a `deepseek` key account with no user file: the key goes in
`DEEPSEEK_API_KEY`. OpenCode takes shed's model as `deepseek/<model>` through `OPENCODE_MODEL`, which its config
(`OPENCODE_CONFIG_CONTENT`) reads; pi takes none (pi-acp passes pi no model) and starts on DeepSeek's default.

`shed agents --json` and the `agents` method list every agent with a record or an installed adapter: `id`,
`name` and `icon` (the record's, else the registry's; absent when neither has one, so a client shows the id), `source` (`built-in` or the user file), `provider` (the record, its `execute` keys absent when it has none, so a tool guard such as drover's reads the keys from here), `installed` and `medians`. `agents.match {id, text}`
applies an agent's limit and auth rules to text of a caller's own (a pane's screen) and returns the `limit`
line, its `resets` time and the `auth` line, as a lane would read them.

Each ACP terminal's `session` in `ls --json` and `get` has `ready_ms`, the time from `run` to the session being
ready (the agent started, `initialize` and `session/new` or `session/load` answered), and `first_token_ms`, the
time from its first prompt to the first chunk of the reply (a tool call before it does not count). Both are
taken once per terminal, so a wake from hibernation does not change them. When a session has both, shed adds
them to `timings.jsonl` beside the state file, and `medians` in `agents` is each agent's `sessions`,
`ready_ms` and `first_token_ms`: the medians over its last `$SHED_MEDIAN_OF` (default 20) such sessions.
