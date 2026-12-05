wire: acp.set
params: SetParams
result: Applied
on: name
input: yes
script: guarded

Change an ACP terminal's `effort` or `policy`, each one given. A change the session can make live (its `effort_live`, `policy_live`) is made at once: `live`. Otherwise nothing changes and the answer is `restart_needed`; called again with `confirm`, the bridge stops the agent once its turn ends, starts it with the new setting and loads the same session (its id and history kept): `restarted`. An effort outside the provider record's `efforts` or a policy the stream driver has no flags for is refused with `INVALID_PARAMS`. The bridge emits `session` with the new values.
