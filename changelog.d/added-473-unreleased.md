- `acp.set` changes a running ACP session's `effort` or `policy`. A change the session can make live is made at
  once: the policy on the ACP driver, and the effort when the agent offers a `thought_level` config option.
  Any other change answers `restart_needed` and changes nothing. Called again with `confirm`, shed restarts the
  agent with the new setting and loads the same session. The `session` gains `effort`, `effort_live`, `policy` and
  `policy_live`.
