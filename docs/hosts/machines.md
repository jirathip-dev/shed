# Remote machines

shed runs agents on other hosts over SSH, with no agent or daemon of its own to install there beyond shed
itself. Key login only; the remote needs `shed` on its non-login `PATH` or at `~/.local/bin/shed`
([releases/install.md](../releases/install.md)), and a server of the same protocol (client and server must
match).

```sh
shed machine add box user@box.example   # NAME TARGET: the server saves it to the config file and holds its link
shed machine ls                         # each machine's state and its link's, since when, and who removed it
shed machine rm box
shed --on box ls                        # any command, run against box's server
shed --on box run --acp claude-acp --name fix --cwd ~/src/app
shed machine stats --on box             # load, memory pressure, swap, disk, terminals by state
```

## A machine with its own SSH settings

`shed machine add box user@box --ssh-config /path/to/ssh_config` reaches the machine with `ssh -F` and that file, in
place of `~/.ssh/config`. The held link, `--on` and the reverse tunnel of the account proxy all use it. The file can set
anything SSH can: an identity file, a known-hosts file, or a `ProxyCommand` for a machine that has no network, such as a
container. shed never changes the file. It must be an absolute path to a file that is yours and that no one else may
write to, because it can start programs; else the machine is not added or not dialled. Its connections are not shared
(`ControlPath=none`), so two machines with the same target and different files never mix.

## The held link

The local server keeps one link to each machine (`ssh <target> shed connect`, the protocol over
stdin/stdout) and reconnects it when it drops. Through it, a machine's terminals show in the local `ls` and
`events` as `<machine>/<name>`, and `get`, `read`, `send`, `keys`, `kill`, `wait`, `approve`, `answer` and
`cancel` take that name. A machine whose link is not up answers `NO_LINK` at once.

The server is the machine list's one writer: `machine add` and `machine rm` ask it, and it writes the config
file. It compares the file with its held links each minute, and at once when the file's modified time moves,
so a hand edit is picked up and logged `by: file`. On the `wire` it is `machine.ls`, a `script: read` method,
so a `shed script` may call it: each machine's state (`added`, `up`, `offline`, `draining`, `key_changed`,
`removed`), its link's state, and `by` (who last added or removed it). A removed machine stays listed for 24 h.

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
