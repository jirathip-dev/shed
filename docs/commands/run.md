`shed run [--name N] [--id ID] [--replace] [--label k=v…] [--cwd D] [--keep] [--size RxC] [--mem-max SIZE] -- <cmd…>`

Start a terminal.
`--id`: the run's id; the same id again answers the same run, so a retry never starts a second; with another name it is `NAME_TAKEN` while that run is listed.
`--replace`: take the name from a holder that is `exited` or `gone`; a live holder is still `NAME_TAKEN`, which names its state and run id.
`--keep`: a lost program is replaced by a shell.
`--size`: rows by columns, default `$SHED_SIZE` of `shed serve`, else 50x200.
`--mem-max` (`200M`, `4G`; default `$SHED_MEM_MAX` of `shed serve`, else none): on Linux with a user systemd that has the memory controller the program gets its own scope with `MemoryMax`; elsewhere the sampler ends the largest process the agent started after two samples over, a guard against sustained use that a fast allocation can pass between samples.
Either is a `mem-limit` event; `shed doctor` says which.
`--idle-after S` reports `idle` after S quiet seconds until the program reports a state (docs/hooks.md); `--env K=V` adds to its environment; `--parent T` (default `$SHED`), `--no-parent`, `--outlive-parent` and `--notify` tie it to the terminal that started it; `--sandbox JSON` runs it in a sandbox (docs/hosts/sandbox.md); `--autostart` starts the server job first.
With `--acp <agent>` it starts an ACP agent instead (docs/acp/run.md): `--policy`, `--judge`, `--questions` (docs/acp/questions.md), `--resume`, `--portable-from`, `--mcp`, `--tools`, `--no-default-mcp`, `--trust-project`, `--meta`, `--model`, `--effort`, `--account`, `--warm`, `--no-hibernate`, `--cloud` (`--workspace git|scratch`, `--fallback-local`, `--no-fallback-local`; docs/hosts/cloud.md).
