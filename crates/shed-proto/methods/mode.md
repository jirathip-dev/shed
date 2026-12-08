wire: acp.mode
params: ModeParams
on: name
input: yes
script: guarded

Switch an ACP terminal's mode to one of its `session.modes`: its bridge asks the agent (`session/set_mode`) and emits `mode` with the new mode, kept as `session.mode`. An id the session does not offer, or a session with no modes, is refused with `INVALID_PARAMS` and nothing is sent.
