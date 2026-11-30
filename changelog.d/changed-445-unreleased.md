- An ACP lane gets its run options as one order from serve, sent with its terminal at its start, instead of an
  argument or `SHED_ACP_*` variable per option. `get` and `ls` show an ACP terminal's `cmd` as
  `shed acp-bridge -- <agent command>`; the agent no longer sees `SHED_ACP_RESUME`, `_MCP`, `_META`, `_JUDGE`,
  `_AUTO` or `SHED_SANDBOX`. Lanes started by the previous release keep running and close as before; one started
  in the moment between a self-update's binary swap and serve's handover exits at once and must be run again.
