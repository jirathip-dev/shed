# Run one

```sh
shed run --acp claude-acp --label issue=7 --cwd /home/user/project
shed send t1 "Fix the failing test"
shed wait t1 --until done waiting-approval rate-limited error
shed approve t1 allow-once        # an option id, or a kind: allow_once, reject_once, …
shed approve t1 allow-once --request 7   # the approval_request with id 7 (default: the oldest)
shed read t1                      # > prompt, [tool] title (status), the final reply
shed read t1 --events             # the same events drawn: › prompt, ✓ kind title, the reply styled
shed read t1 --events --json      # each event with its seq; page with --before <seq> --lines <n>
shed answer t1 color=blue         # a form the agent asks with (run --questions; questions.md)
shed send --steer t1 "Keep the old name"   # into the running turn (steer.md)
shed cancel t1                    # or: shed keys t1 esc
shed model t1 opus                # one of `shed get t1`'s session.models
shed mode t1 plan                 # one of `shed get t1`'s session.modes
shed run --acp claude-acp --resume <session id>   # continue a session (`agents sessions`, `shed get`'s session.id)
shed run --acp claude-acp --mcp servers.json      # with MCP servers (mcp.md)
shed run --acp claude-acp --meta '{"k": 1}'       # with session options (session-options.md)
shed send t1 "/review src/"                       # a slash command is an ordinary prompt
```

`--policy allow|deny|ask|judge` (default `ask`) answers permission requests: `allow` and `deny` pick the first
allow or reject option at once; `ask` reports `waiting-approval` (note: the tool) until `shed approve`; `judge` runs
`--judge "<cmd> <args…>"` (split at whitespace) for each request and denies when it fails, prints no verdict or takes
over `--judge-secs` (default 30): the `run` method in [protocol.md](../protocol.md) has its input and output. With a command
after `--`, `run --acp <id> -- <cmd…>` runs that command as the adapter instead of the installed one.

The state is `working` from `send` until the turn ends, and `done` (note: the stop reason, e.g. `end_turn` or
`cancelled`) after; an agent error is `error`; [Lane states](lane-states.md) has them all. When a message
moves the lane to `working`, `shed events` shows that before the `turn` it starts, however quick the agent is. A lane
already `working` gets no second one, and a lane with an open form stays `blocked` ([Questions](questions.md)). A turn also
ends as `error` when the agent's login failed (note `auth: <the line>`, see [Accounts](../accounts/accounts.md)) or when
it hears nothing from the agent for `$SHED_TURN_IDLE_TIMEOUT` seconds in the environment of `shed serve`
(default 1800; note `no response`). Anything the agent sends counts: every update (thought chunks, plans,
usage, tool-call progress), any request, and each line it writes to stderr; a permission request waiting for
`approve`, or a [form](questions.md) waiting for `answer`, does not time out. The default is long because a model thinking at high effort can send nothing
for minutes on a healthy turn, and the watchdog is off while a tool call is `pending` or `in_progress`; an expired login is caught at once by its reply, so the watchdog is only a
backstop for an agent that really hangs. `shed events`
streams `turn`, `text` (reply chunks), `tool_call` (each status change, with ACP's `locations` paths and its
`raw_input` up to 4 KiB; a command's `completed` or `failed` update adds its `exit_code` and the end of its [`output`](command-output.md) when the agent reports them), `plan`, `mode` (the mode changed: `shed mode`'s switch or the agent's own, also kept as `session.mode`), `approval_request` (its `id`, the `tool`, the `options` and ACP's
`toolCall` as `call`, without `content`), `approved`, `question` and `question_closed` ([Questions](questions.md)), `steer` (what became of a [message into the running turn](steer.md)), `reply` (the whole reply and its `stop_reason`), `session` (its id, the current `model` and the
`models`, [`model_used`](model-used.md), the model that wrote the latest reply, the current `mode` and the `modes` (`[id, name, description]` in the agent's order), also kept as the terminal's `session`) and `usage` (the agent's `usage_update`: tokens `used` of the
context window's `size` and the session's `cost`, also kept as `session.usage`; `shed top` shows it as
`TOKENS`, e.g. `53k/200k`) next to the usual `started`, `state` and `exited`; see [protocol.md](../protocol.md).

ACP's `usage_update` has no cache counts, so for an agent whose provider record has a `[quota]` table shed
also reads the turn's tokens from each prompt response's `_meta` (for `claude-acp`, `_meta.quota.token_count`):
`usage.turn` and `usage.total` (the session's sum since the lane started, kept through a hibernation) each
hold `input`, `cache_read`, `cache_write` and `output`. A response without them, or with a counter that is
not a number, leaves both out. An agent that sends token counts but no `usage_update` has a `usage` without
`used` and `size`, and `-` as its `TOKENS`. `shed top`'s `CACHE` is the last turn's cache reads as a share of all its input,
`cache_read / (input + cache_read + cache_write)`, and `-` without a count. A low share on a turn that
follows others means the prompt cache was lost: a model switch, a changed system prompt or tools, or a gap
past the cache's lifetime (minutes) before a hibernated lane woke. The first turn of a session is always low,
since it writes the cache. Codex reports cache reads but no cache writes, and has no `[quota]` record yet.

shed also times each turn from the stream it already reads, with no extra calls: `session.stats` (sent in a
`session` event as each turn ends) holds `turns`, the prompt turns completed this session, and for the last
`turn` and the session's `total` where the time went: `generating_ms` (the agent streaming, no tool call open
and nothing waiting), `tools_ms` (a tool call open, from its start to its end) and `waiting_ms` (a permission
request, an open form or a usage limit holding the turn), plus `output_rate`, output tokens per generating second, when the
turns carry token counts. A cancelled or failed turn is not counted. `shed ls` shows the session's rate as
`TOK/S`.

shed owns sessions, whatever the agent offers. Each session shed runs has a record `sessions/<id>.json` (a
`SessionRecord` in [protocol.md](../protocol.md): `id`, `agent`, `cwd`, `title`, the first prompt's first line,
`updated`, the last turn's end, `turns`, and its terminal's `labels` and `source`, copied at `run` and
updated by each `label.set`; a `--resume` keeps the ones it has) and a transcript `sessions/<id>.jsonl`, beside
the state file (0600 in a 0700 folder; in a file name each byte of the id outside `[A-Za-z0-9._-]` is written `%XX`). `read` finds a
terminal's transcript by its `session.id`, and `session.driver` says how the lane talks to its agent (`acp`, or
`stream`: [The stream driver](stream-driver.md)).
`shed agents sessions <id>` lists shed's own sessions of that agent, newest first, from the records alone: it
starts no agent and needs none installed; `--json` gives the records, each with its `transcript` path. The
`sessions.ls` method returns the same records, filtered by `agent`, `labels` and `source`; a record written
before labels and source were kept has neither. It no
longer asks the agent (`session/list`): a session shed never ran is not listed.

Use `shed run --name next --acp codex-acp --portable-from <id>` from the same workspace,
then `shed send next "Continue the review"`, to start fresh without loading the source
provider session. This shares recent visible text, which can contain private information,
with the chosen agent and account. Only use this with a trusted target. The local
`run.portable_from` option snapshots up to eight complete prompt/reply pairs from the
last 512 KiB of the selected Shed transcript, within 16 KiB of JSON. The first prompt
carries the snapshot. The stored turn and title contain the new request alone.
Tools, attachments, provider reasoning records and earlier ancestors are not replayed.
An unreadable transcript record is skipped, along with any pair it breaks.
Missing history, an oversized latest pair or a different workspace fails the launch.
The new session has handoff labels and follows ordinary wake behavior thereafter.
Use portable continuation again to cross another account boundary.

`--resume <id>` (the `run` method's `resume`) needs an agent that advertises `loadSession`, else the terminal
ends as `error`. shed replays its own transcript of the session first: those events carry `"replay": true`,
so `read` shows the whole conversation, and then the agent loads the session (`session/load`); whatever the
agent replays during the load is dropped. A session shed never ran resumes with no earlier history shown,
gets its record then and is listed from then on. `shed rm` of the terminal deletes the session's record and
transcript at once (and still sends `session/close` when the agent offers it); otherwise the server deletes a
session `keep_days` days after its last turn: `keep_days` of `[sessions]` in the config file, else
`$SHED_SESSIONS_KEEP`, else 30. Transcripts written by an older build as
`acp/<name>.jsonl` are renamed to `sessions/<id>.jsonl` when the server loads its state, so a lane still
running under the old bridge across a handover keeps writing the same file. The session id survives a server restart in the lost
terminal's `shed get`; a running ACP terminal itself survives one, its `read` and state up to date. `shed model` (the `acp.model` method) sets the agent's `model` config option
(`session/set_config_option`; the SDK shed uses has no `session/set_model`). `shed mode` (the `acp.mode` method, the `wire` name in `crates/shed-proto/methods/mode.md`)
sends `session/set_mode` with one of the session's `modes`, ids passed through as the agent names them; an id
not offered, or an agent with no modes, is refused and nothing is sent.
