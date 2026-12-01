- ACP session stats: `session.stats` on `get`, `ls --json` and the `session` event sent as each turn ends
  carries `turns` (prompt turns completed) and, for the last turn and the session, the time spent
  `generating_ms`, in `tools_ms` and `waiting_ms` (asks, usage limits), and `output_rate` (output tokens per
  generating second, with token counts). `shed ls` shows the session's rate as `TOK/S`.
