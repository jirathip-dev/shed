# Session picks

`shed run --acp <agent> --model <m> --effort <e>` places each pick by the agent's [record](provider-records.md):
`model_env` or `model_args` and `effort_args` put it on the agent's start. With no such key on the ACP driver,
the pick is the session's to set (`Picked`'s `session_model` and `session_effort`, from `Provider::pick`): on
`session/new`, before the session reports ready, the bridge sets the agent's `model` or `thought_level` option
with `session/set_config_option`, so the first `session` event and `shed get` already show it. A value the
session's option does not list, or an agent with no such option, stops the start: the terminal goes to `error`
with the values it lists.

An effort that `effort_args` put on the start is set in the session too, when the agent offers a `thought_level`
option: the adapters of Claude (0.119.2) and Codex (2.13.0) do not read it from their arguments, so without this the
lane runs at the agent's own default. An agent with no such option is trusted to have read its arguments. A value the
option does not list does not stop this start: it is a line on the lane's terminal, and the lane runs at what the
option reads.

## The effort shown

The `session` event, `shed get` and `shed ls --json` show one effort by one rule: what the agent's `thought_level`
option reads after the pick is set in it, or without such an option the effort given at the start. It changes after
`acp.set` or when the agent reports another one (`config_option_update`); an update older than the agent's answer to
the pick does not count, unless that answer is a refusal. A lane started with no effort shows what the option reads,
which can be a word that is no level, such as `default`.

A variable of the agent's own can still win over the session, and shed does not see that: with
`CLAUDE_CODE_EFFORT_LEVEL` in its environment Claude runs at that level whatever its option reads.

## Resumed sessions

A resumed session (`session/load`) keeps its own model, and its own effort when the record has no `effort_args`. With
`effort_args` the effort is set again each time the session is loaded: after a sleep, a restart, a move to another
account, and `run --resume` with an effort. On a [cloud VM](../hosts/cloud.md#the-agent-on-the-vm)
the picks are set again, and with `session_effort` in `[proxy.vm]` the session sets the effort there whatever `effort_args` says.
What is set again is what the agent last took or reported. A model or effort it refused is not kept: what its option
reads takes the place, so the refusal is said once and not at each wake. A new model brings its own effort, or none.
A pick the resumed session does not take is a line on the lane's terminal (`shed attach`), and the lane goes on.

A model missing from the list `shed models ls` keeps for the agent and account is refused at `run` with
`INVALID_PARAMS`; with no list kept yet, the session decides. The stream driver takes no pick without words.
