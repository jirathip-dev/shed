- `label.set` changes a live terminal's labels (`k=v` sets, a bare `k` removes; `<machine>/<name>` on a linked
  machine); `ls`, `get` and a new `labels` event show the change. Each terminal now carries a `source` the server
  stamps from the running client's `hello` (its new `client` name, else its tool, else `unknown`); no client can
  set or change it, and `run` drops a `source` label.
