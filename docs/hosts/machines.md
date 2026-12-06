# Remote machines

shed runs agents on other hosts over SSH, with no agent or daemon of its own to install there beyond shed
itself. Key login only; the remote needs `shed` on its non-login `PATH` or at `~/.local/bin/shed`
([releases/install.md](../releases/install.md)), and a server of the same protocol (client and server must
match).

```sh
shed machine add box user@box.example   # NAME TARGET: saved to the config file, its link held from now on
shed machine ls                         # each link: up, reconnecting or down, since when and why
shed machine rm box
shed --on box ls                        # any command, run against box's server
shed --on box run --acp claude-acp --name fix --cwd ~/src/app
shed machine stats --on box             # load, memory pressure, swap, disk, terminals by state
```

## The held link

The local server keeps one link to each machine (`ssh <target> shed connect`, the protocol over
stdin/stdout) and reconnects it when it drops. Through it, a machine's terminals show in the local `ls` and
`events` as `<machine>/<name>`, and `get`, `read`, `send`, `keys`, `kill`, `wait`, `approve` and `cancel` take
that name. `machine ls --json` and the `machine.links` method show each link's state; a machine whose link is
not up answers `NO_LINK` at once.

Links go one hop: a server answers another's link with its own terminals and events only and routes no call
on, so two machines may link each other and each sees only the other's own.

## Programs without a terminal

`shed exec [--on M] [--cwd D] [--timeout S] [-i] -- CMD…` runs a program and returns exactly its stdout,
stderr and exit code; nothing it started outlives it. `shed file read|write [--on M] PATH` reads a file or
replaces it with stdin. A reply over 8 MiB is an error, never cut.

## More

- [installs.md](installs.md): moving a release of shed (or its caller's binary) onto a host
- [secrets.md](secrets.md): shed's own secrets on the main host
- [sandbox.md](sandbox.md): running a terminal or `exec` in a sandbox
- [The `machine.*` methods](../protocol.md#machineadd) in the protocol
