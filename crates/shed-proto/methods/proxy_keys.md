wire: proxy.keys
result: Vec<ProxyKey>
script: guarded

The token proxy's per-run keys, newest first: each one's id, terminal, run id, account, state and `flow` (issued, in use or ended); never a key.
