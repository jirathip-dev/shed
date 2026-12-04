- `changes` (S8): one server-wide stream, beside the per-terminal `events`, of `account_added`,
  `account_state` (signed out, ready, limited, drifted), `account_removed`, `link_added`, `link_state` (up,
  reconnecting, down), `link_removed`, `secret_set` and `secret_removed`, each by name only: no token, key
  or secret value is ever in one. A Settings view subscribes once instead of polling.
