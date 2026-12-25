# Session picks

`shed run --acp <agent> --model <m> --effort <e>` places each pick by the agent's [record](provider-records.md):
`model_env` or `model_args` and `effort_args` put it on the agent's start. With no such key on the ACP driver,
the pick is the session's to set (`Picked`'s `session_model` and `session_effort`, from `Provider::pick`): on
`session/new`, before the session reports ready, the bridge sets the agent's `model` or `thought_level` option
with `session/set_config_option`, so the first `session` event and `shed get` already show it. A value the
session's option does not list, or an agent with no such option, stops the start: the terminal goes to `error`
with the values it lists. A resumed session (`session/load`) keeps its own; on a [cloud VM](../hosts/cloud.md#the-agent-on-the-vm)
the picks are set again, and with `session_effort` in `[proxy.vm]` the session sets the effort there whatever `effort_args` says.
What is set again is what the agent last took: a model or effort it refused is not kept, and a new model brings its own effort, or none.
A pick the resumed session does not take is a line on the lane's terminal (`shed attach`), and the lane goes on.

A model missing from the list `shed models ls` keeps for the agent and account is refused at `run` with
`INVALID_PARAMS`; with no list kept yet, the session decides. The stream driver takes no pick without words.
