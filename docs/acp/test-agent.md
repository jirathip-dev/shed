# The tests' agent and their clock

shed's tests run in one process a crate. `shed serve`, the ACP bridge, the agent and `ssh` are threads of the test
(`crates/shed/tests/it/common.rs`), each with its own variables, folder and exit code, and all on one clock.
`server.1.advance(…)` moves that clock, so a test of a deadline, a heartbeat or a backoff takes no real time.
A test about processes (handover, signals, the lock, autostart, memory) starts real ones.

The agent, `fake-acp` (`crates/shed/tests/it/agent`), is a scripted ACP v1 server. It checks each client message for
the fields the schema requires and exits 3, with the reason on stderr, on the first that does not fit.
`crates/shed/tests/fake_acp.py` is a smaller one for the tests and benches that need a process.

## Prompts

A prompt's first word picks what it does; any other prompt gets the reply `you said: <prompt>`.

| Prompt | What it does |
|---|---|
| `account`, `account limit`, `account keep` | Replies with the name of `$FAKE_HOME` and whether the session's file is in it. `limit` keeps the file and hits the usage limit; `keep` only keeps it. |
| `args`, `env NAME` | Replies with its arguments, or with the length of a variable. |
| `ask`, `ask two`, `ask odd`, `ask back`, `ask end`, `ask later`, `ask while FILE`, `ask anyway` | A form with one choice, several choices, a text and a whole number, then a line for each answer, with only the text's length. `two` sends two; `odd` adds a field of an unknown type and a `url` request; `back` takes it back; `end` ends the turn without waiting; `later` sends the form once the turn has ended; `while` sends it once `FILE` is there and takes it back once it is gone; `anyway` asks a client that declared no forms. |
| `auth`, `unauth` | The expired-login reply of an adapter, or its `Authentication required` error. |
| `blocks` | One line per block after the text: its type and sha256, text or link. |
| `busy` | A tool call with a progress update every 0.3 s for 2.4 s. |
| `by MODEL`, `by MODEL subagent`, `by MODEL child` | A reply whose `_meta` names the model that wrote it, as the agent's, a subagent's or a child session's. |
| `commands` | The slash commands `/plan` twice, then `/plan` and `/review`. |
| `effort`, `effort ID` | Replies with the effort it runs at, after switching itself to `ID` with a `config_option_update`. |
| `join` | One chunk, then waits for a message to join the turn: `fail` is not delivered, `refuse` gets an error, `late` ends the turn and is told no turn runs, `blocks` replies as that prompt does, and any other joins and is the rest of the reply. |
| `mcp` | Starts each stdio MCP server of the session, lists its tools and calls `read` and `drop`. |
| `mode ID` | Switches itself to a mode. |
| `pair` | Two tool calls, each with a permission request, both in flight. |
| `proxy PATH`, `proxy limit` | A call to `$FAKE_BASE_URL`, or the usage limit. |
| `quota`, `usage` | A `usage_update`, with an adapter's token counts for `quota`. |
| `replay` | The recorded updates of `--replay FILE`. |
| `silent`, `slow` | Nothing, or one chunk, then waits for a cancel. |
| `tokens` | An adapter's token counts, with no `usage_update`. |
| `tool` | A plan, a mode change, a tool call and a permission request. |
| `unknown` | An update of a kind no schema has. |

## Options

- `--history FILE` keeps the session in a file and advertises `loadSession`. `--unique` names each session
  `sess-<pid>` instead of `sess-1`.
- `--sessions` advertises `session/list`, `session/close` and `session/load`. `--closed FILE` logs each close.
- `--mcp FILE` is the MCP servers a session must get, `--mcp-any` takes any, and `--mcp-caps http,sse` advertises kinds.
- `--prompt-caps image,audio,embeddedContext`, `--modes` and `--effort-option` advertise those.
  `--effort-from ID` also offers an effort option, with `default`, `low`, `medium` and `high`, that every start of it reads as `ID`.
  Like the real adapters it does not read an `--effort` in its arguments.
- `--steer` advertises `_session/steering`.
- `--meta FILE` is the `_meta` a session must get. `--v2` answers with protocol version 2.
