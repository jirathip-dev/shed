wire: label.set
params: LabelSetParams
result: TerminalInfo
on: name
script: guarded

Change a terminal's labels, in order: `k=v` sets `k` to `v` and a bare `k` removes it, with `run`'s key rules (non-empty, no `=`); `<machine>/<name>` changes one on a linked machine.
The terminal's events carry the new labels from a `labels` event on. `source` is the server's stamp (`hello`'s `client`), not a label: setting or removing it is refused with `INVALID_PARAMS`, and `run` drops a `source` label.
