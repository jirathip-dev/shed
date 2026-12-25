# The model that answered

A session's `model` is the choice in the agent's menu, and `models` gives its name. Neither proves which model wrote
a reply: an agent can move to another one during a run, for example a fallback. `model_used`, in the `session` event,
`shed get` and `shed ls --json`, is the exact model id of the agent's latest reply, as the provider writes it.

```sh
shed get t1 --json | jq -c '.session | {model, model_used}'   # {"model":"opus","model_used":"claude-opus-5-6"}
```

- It is absent until the agent has replied, and for an agent that does not say. It is never filled in from `model`, so
  absent always means "not known".
- It changes when a later reply comes from another model, with one `session` event for the change. After `shed model` it
  still names the last reply's model, until the next reply.
- A subagent's reply does not change it, nor does a message the agent program writes itself, such as an error.
- A lane keeps it over a sleep, a restart and a move to another account. A lane started with `--resume` shows it from
  its next reply: the history the agent replays does not count.
- shed reads it from the lines the agent already sends, and opens no session log for it. A lane on a
  [cloud VM](../hosts/cloud.md) runs the same adapter over ACP and shows it the same way.

## Where it comes from

On the ACP driver the record's `[model_used]` table says it (`ModelUsed::read`), so an agent is added there with no
change to shared code:

```toml
[model_used]
update = "usage_update"                          # the `sessionUpdate` kind that carries the model
path = ["_claude/model"]                         # the keys from its `_meta` down to the id
subagent = ["claudeCode", "parentToolUseId"]     # optional: a `_meta` value only a subagent's update has
ignore = ["<synthetic>"]                         # optional: ids the agent program signs its own messages with
```

An update for another session id, such as a child session's, does not count either. On the
[stream driver](stream-driver.md) the provider's wire hears it from the agent's own lines, and `ignore` holds there too.

## Which agents say it

Checked on 2026-12-25, in the adapters shed installs unless noted.

| Agent | `model_used` | What was found |
|---|---|---|
| Claude (`claude-agent-acp` 0.117.0, 0.119.2) | yes, both drivers | `_meta["_claude/model"]` on each `usage_update`: the model of the API's own answer, main thread only, without `<synthetic>` messages. On the stream driver, `message.model` of each `assistant` line. |
| Codex (`codex-acp` 2.13.0 with Codex 0.172.0) | no | `_meta.quota.model_usage` repeats the picked model. A reroute is only prose in the stream. The session log has the model asked for (`turn_context`). Codex 0.177.4 adds a `model` to the log's `token_usage_record`; one sample was seen, so what it means is not known. |
| Gemini (`gemini-cli` 0.70.0) | no | `_meta.quota.model_usage` counts tokens by the model chosen before the request, so a fallback during the request is counted under the wrong model, and its rows do not say which came last. |
| Antigravity (`antigravity-acp` 1.5.2) | no | None found in the stream: its `usage_update` is built from two sizes. Its own store is a SQLite file of binary records. |
| Copilot 365 (0.3.0) | no | None: it sends text only. |
| OpenCode (1.19.6, the published package, not run) | no | Its `usage_update` and prompt response carry no model. |
| Pi (`pi-acp` 0.0.36, the published package, not run) | no | None in what it sends. |
| DeepSeek | no | An account for OpenCode and Pi, not an agent of its own. |
