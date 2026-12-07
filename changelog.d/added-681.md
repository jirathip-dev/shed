- ACP modes: a session keeps the modes its agent offers; `get` and the `session` event show the current `mode`
  and the `modes` (`[id, name, description]`, in the agent's order). `acp.mode` (`shed mode <name> <id>`) switches
  to one of them through `session/set_mode` and refuses an id not offered, or a session with no modes, sending
  nothing. A switch, by shed or by the agent, is a `mode` event and updates `session.mode`.
