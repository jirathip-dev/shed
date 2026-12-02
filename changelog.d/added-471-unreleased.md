- A session record now keeps its terminal's `labels` (from `run`, then each `label.set`) and its `source`; records
  written before have neither. The new `sessions.ls` method lists the records `shed agents sessions` prints,
  filtered by `agent`, `labels` and `source`. How long records are kept is `keep_days` of `[sessions]` in the
  config file (default 30); `$SHED_SESSIONS_KEEP` still applies when the config file does not set it.
