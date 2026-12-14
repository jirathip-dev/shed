wire: changes
stream: Change
script: refused

Stream server-wide changes: accounts added, removed or changing flow state, links added, removed or changing flow state (`down`, `reconnecting`, `up`, `slow`, `hung`), and secrets set or removed, each one line by name only, never a token, key or secret value.
After the response the server writes one change per line as it happens, and never closes the connection; closing it unsubscribes. Nothing is replayed: read `account.ls`, `machine.ls` and `secret.ls` once after subscribing.
Account states are checked after each `account.*` call and once a minute.
A client more than 1,024 changes behind gets `{"jsonrpc":"2.0","method":"lagged"}` and the connection is closed; it subscribes again and reads the lists again.
A connection that sent `heartbeat` gets `{"jsonrpc":"2.0","method":"heartbeat"}` lines when idle.
