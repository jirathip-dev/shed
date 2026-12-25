wire: emit
params: EmitParams
script: refused

Emit one of an ACP terminal's structured events (`turn`, `text`, `tool_call`, `plan`, `mode`, `approval_request`, `approved`, `question`, `question_closed`, `reply`); its bridge (`shed run --acp`) calls this.
Other events are refused.
