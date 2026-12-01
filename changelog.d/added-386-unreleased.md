- Each login's usage reading carries `extra`: whether the account draws paid extra usage now. A Claude lane's
  `rate_limit_event` becomes a `quota` event that updates its login's reading, and Claude's probe asks Claude
  Code's `get_usage` control request (no model call) instead of reading `/usage`. A probe that reads no window
  leaves no reading, never the old one.
