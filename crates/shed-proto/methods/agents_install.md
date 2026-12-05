wire: agents.install
params: AgentsInstall
result: TerminalInfo
script: refused

Install agent `id` from the registry, or update it to the registry's version, as `shed agents add <id> --update` does, in a terminal `agents-install-<id>`: its output is the progress, its exit code the outcome, and `agents` lists the result. A second call while it runs returns the same terminal.
Only a local-socket client may call it, as it runs installers on the host: a machine link's connection (a paired or linked client) is `LOCAL_ONLY` and nothing runs.
