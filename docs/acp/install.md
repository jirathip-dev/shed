# Install an agent

```sh
shed agents add claude-acp      # or codex-acp, pi-acp, gemini, …
shed agents add claude-acp --update # install, or move it to the registry's version
shed agents                     # id, pinned version, distribution, command, name and icon
shed agents rm claude-acp
shed agents sessions claude-acp # shed's sessions of this agent: id, last turn (unix s), folder, title
```

`add` reads the ACP registry (`--registry <url|file>`, default
`https://cdn.agentclientprotocol.com/registry/v1/latest/registry.json`) and installs the version it lists now:
this platform's `binary` entry (downloaded with `curl`, checked against its `sha256`, unpacked under
`agents/<id>/<version>/` beside the state file), else the `npx` package (installed once with
`npm install --prefix agents/<id>/<version>` and run as `node <its bin>`, so no `npm exec` stays beside the
adapter), else `uvx <package>`. The entry's `args` and `env` are kept, and its `name` and `icon` when it has them. Each `add` that reads the
registry also gives an agent installed before names existed the registry's `name` and `icon`, its version and
command unchanged; a registry it cannot read changes nothing. A failed `npm install`, or a package with
no `bin`, fails `add` and records nothing; an agent recorded earlier as `npx -y …` runs as before until `rm` and
`add` move it to the new form. The result goes to `agents.json` beside the state file. `add` refuses an installed
agent; `add --update` installs the registry's version beside it, records it and then deletes the old version's
folder (the same version again changes nothing). `add` prints each step (reading the registry, downloading,
unpacking, `npm install`) on stderr.

A local client installs or updates one with the `agents.install` method: it runs `shed agents add <id> --update`
in the terminal `agents-install-<id>`, whose output is the progress and whose exit code the outcome. A machine
link's connection (a paired or linked client) is refused `LOCAL_ONLY` and nothing runs.
