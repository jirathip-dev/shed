# Record keys

<!-- Generated from crates/shed-proto-agents/record/ by `just generate`; do not edit. -->

Every key of a [provider record](provider-records.md), in name order; a table key is written `[key]`. Every key is
optional. The accounts' design is [docs/architecture/accounts/](../architecture/accounts/README.md).

| key | what it says |
|---|---|
| `agent` | the agent program's own name; a record whose `agent` is another record's runs on that record's accounts |
| `auth_errors` | text in a line of a turn's or a session's error that says the login expired; not looked for in a reply, which may only quote it |
| `auth_failures` | text in a line that says the login expired, in a reply as well as in an error: only for an agent that reports the failure as its reply |
| `[balance]` | the balance probe: the API's `url`, the `auth` header (`{token}` stands for the key), the keys and indexes down to the answer's `currency` and `total`, and how long a reading is `fresh`. See [Balance](../accounts/balance.md) |
| `[cache]` | `plan` and `api`, the prompt cache's lifetime in seconds on each login, and `api_vars`, the variables that mean an API key; see [Prompt cache](prompt-cache.md) |
| `caller` | with `caller = true` a lane's adapter or stream driver starts with `caller_var` set to `shed`, or to the record's `env` value for it, a run's own `--env` winning over both; off, shed sets nothing and the adapter's own value stands |
| `caller_var` | the variable that names the program calling the agent |
| `[calls]` | how its tool calls read: the title of an MCP call (`mcp`, as `<before>{server}<between>{tool}`), whether a command is its title (`run_title`) and whether its calls name their subject reliably (`subjects`); see [Session setup](session-setup.md) |
| `[capabilities]` | what a session of the agent can do where its driver does not say: each flag of a session's `capabilities` in [the protocol](../protocol.md#events), `true` or `false`, a flag left out unknown; a stream session takes them as they are, an ACP session's handshake overrides each it states |
| `[command_output]` | how the agent gives what a command printed: the `_meta` keys whose `data` is the next of the `pieces` or the `whole` so far, whether its `content` text is `fenced` as Markdown code, and the words of the `exit_line` it puts above a failed command's output itself. Without it, the output is the `content` text of the call's last update; see [A command's output](command-output.md) |
| `config_dir_var` | the variable that points the agent at its config folder, where its login lives |
| `[credentials]` | the drift check: the credentials `file` in the config folder, the `default_dir` under the home folder, the keychain `service` for `default` and the `folder_hash` digits of the folder path's sha256 a named folder's service ends in, the `keychain` command that prints an item (`{service}`) and the exit status it gives when the item is `missing`. Without it, no drift check; see [Drift](../accounts/drift.md) |
| `default_folder` | the CLI's own config folder, `~/` for home: where `default`'s sessions are copied from, never to; see [Persona folders](persona-folders.md) |
| `driver` | which driver runs its lanes: `acp` (its ACP adapter) or `stream` (its own JSON-lines mode) |
| `effort_args` | the adapter's arguments that set the effort, `{effort}` standing for the level |
| `efforts` | the effort levels it takes |
| `[env]` | variables its logins, status checks and runs on an account get |
| `[execute]` | `command_keys` and `cwd_keys`, the `rawInput` keys of an `execute` tool call that carry its shell command and its working folder, in the order a client tries them; each list needs one key or more, none empty, and a user file's `[execute]` replaces both lists |
| `icon` | the icon a client shows for the agent, over the registry's, passed on as written: a URL, a data URI or a file path |
| `id` | the ACP agent id; a record without one takes its file's name |
| `install` | the command that installs the program |
| `limit` | text in a line that says a usage limit was hit: anywhere in an error's, but at the start of a reply's last line, after "You've" or "You have" if it has one |
| `limit_errors` | text in a turn's error, such as a code in its data at any depth, that says a usage limit was hit; not looked for in a reply. `agents` leaves it out for a client on protocol 13 or older, which refuses a record with a key it does not know |
| `login` | the agent's own command to sign in |
| `[login_share]` | the sign-in a persona's config folder takes from `default_folder`; see [Persona folders](persona-folders.md) |
| `logout` | the agent's own command to sign out |
| `model_args` | the adapter's arguments that set the model, `{model}` standing for the pick |
| `model_env` | the variable that sets the model, where the adapter takes one |
| `[model_used]` | where the agent names the model that wrote a reply: the `update` kind (`sessionUpdate`) and the `path` of keys from its `_meta` down to the id, the `subagent` path only a subagent's update has, and the ids to `ignore`, which sign what the agent program writes itself. Without it, a session has no `model_used`; see [The model that answered](model-used.md) |
| `models` | the models a start may name, `[id, name]` pairs |
| `name` | the name a client shows for the agent, over the registry's |
| `[price]` | the price per million tokens (`currency`, `input`, `cache_read`, `cache_write`, `output`), for an API-key account's cost when the agent reports none; see [Spend](../accounts/spend.md) |
| `[proxy]` | the upstream, allowed `paths`, run variables (`base_url_var`, `key_var`), `auth` header, `append`/`strip` headers, `mode`, `[proxy.oauth]` interactive OAuth refresh, and `[proxy.vm]` throwaway VM bootstrap |
| `[quota]` | `path`, the keys from a prompt response's `_meta` down to the turn's counters, and the `input`, `cache_read`, `cache_write` and `output` keys in it; see [Run one](run.md) |
| `[remote_login]` | the login finished on another device: its `command` (the record's `login` when unset), the text the sign-in `link` starts with, the `code` text on the line above a one-time code the link's page asks for, and the `answer`: `paste` (typed into the login), `callback` (a localhost address, fetched on the host) or `none` (the login finishes by itself). See [Remote login](../accounts/remote-login.md) |
| `resets` | markers in a limit line, or in any line of an error with one of `limit_errors`, that the reset time follows; one that ends in "in" gives a span, such as `in 2h 5m` |
| `[sandbox]` | what it needs inside a sandbox |
| `scrub` | variables, besides `[cache] api_vars`, a run on an account never inherits |
| `[session]` | how a session is set up: where the brief goes (`brief`), the constants that hide the personal setup (`hide`), the tool list (`tools`) and each built-in's switch (`builtins`), what makes it ask (`ask`) and where an app's settings go (`settings`); each absence is a gap `Provider::session` reports; see [Session setup](session-setup.md) |
| `session_files` | where a session's transcript lives in the config folder; `{session}` is its id |
| `settings_var` | the variable that names its settings |
| `setup_files` | the entries of the config folder that are a setup (instructions, settings, hooks, skills), not a login |
| `setup_ignore` | paths under `setup_files` the agent writes itself (Claude: `<setup>/skills/synced`, `<setup>/plugins/synced`, `<setup>/plugins/store`, `<setup>/plugins/.last_inuse_sweep`); a `setup_files` folder holding only these is no setup |
| `[stale_lock]` | a lock a killed agent leaves in its config folder: its `file` and the `secs` after which an empty one unchanged is stale, cleared before a start |
| `status` | the agent's own command to print who is signed in |
| `[status_read]` | how to read `status`: its `format` (`json`), the `signed_in` key whose `true` means signed in, the `who` keys (the first one set wins) and the `how` key (how it signed in); see [Reading the status](../accounts/status-read.md) |
| `[stream]` | the stream driver's data, the agent's own JSON-lines mode, with its `model` and `effort` arguments (`Provider::pick` places a model and an effort for the driver that runs) |
| `[token]` | the setup-token command, the token's `prefix` and how many `days` it is good for |
| `token_var` | the variable that carries a login token |
| `[usage]` | the usage probe: its `command`, `env` and `unset`, how long a reading is `fresh` and how long a limit is `hold`, and one `[[usage.windows]]` per window: its `id`, the `line` it starts with, the `used` marker after the percentage and the `resets` marker before the reset time. See [Usage limits](../accounts/limits.md) |
