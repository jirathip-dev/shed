# Running shed serve as a user job

`shed install` also installs the job that keeps shed on main's latest release; see
[self-update.md](self-update.md).

`shed serve` is the per-user server: it owns the terminals, the state file and the socket. Run it as a
user job so it starts at login and comes back after a crash:

```sh
shed install     # writes the job files for this binary and loads a job that changed or is not loaded
shed doctor      # job file, loaded, socket, version, log: `ok` or `FAIL … fix: <line>`
shed uninstall   # unloads both jobs and removes their files
```

farrier-service renders, loads and removes the jobs; each verb is safe to run twice. A job file with
other contents is reported, not replaced, unless you pass `shed install --force`. The texts it writes
are farrier's golden copies in [`fixtures/units/`](https://github.com/jirathip-dev/farrier/tree/d34a7bb8388ef183c981dc01483634a87f0d3495/fixtures/units) (`dev.shed.serve.*`,
`dev.shed.update.*`).

launchd keeps running what it was last given, so a job can run another binary than its plist names. `shed doctor`
then fails `loaded` (or `update`) with both paths and `fix: launchctl bootout … && launchctl bootstrap …`. Run that
line outside shed, since it ends the server; `launchctl kickstart` and `shed install` keep the wrong binary.

`$SHED_SERVICE_TOOLS` is an absolute folder whose `launchctl` or `systemctl` shed runs in place of the host's; the
tests put a fake there. A debug build, or any build cargo runs (`$CARGO_MANIFEST_DIR` is set), never runs the
host's own: without that folder every service command fails before it writes a job file.

| | Socket (mode 0600) | State file (mode 0600) |
|---|---|---|
| macOS | `~/Library/Caches/shed/shed.sock` | `~/Library/Application Support/shed/state.json` |
| Linux | `$XDG_RUNTIME_DIR/shed.sock` | `$XDG_STATE_HOME/shed/state.json` (default `~/.local/state`) |

`shed serve --dir DIR` puts both in `DIR` instead. Only one server answers per socket; a second one
exits with an error.

## macOS (launchd)

`shed install` writes `~/Library/LaunchAgents/dev.shed.serve.plist` and `dev.shed.update.plist`, logging to
`~/Library/Logs/dev.shed.serve.log` and `dev.shed.update.log`:

```
$ shed install
dev.shed.serve: written
dev.shed.update: written
```

## Linux (systemd)

`shed install` writes `~/.config/systemd/user/dev.shed.serve.service`, `dev.shed.update.service` and
`dev.shed.update.timer`, and removes the older `shed.service` and `shed-update.*` units (on macOS, the
`shed` and `shed-update` plists). A `shed self-update` pass does the same for an old-named updater: it loads
`dev.shed.update` first, then drops `shed-update.*`; until then `shed doctor` fails `update` with
`fix: shed install`. To keep the server running while logged out:

```sh
loginctl enable-linger "$USER"
```

## Out of memory

An out-of-memory kill ends only the process it picks. The unit has `OOMPolicy=continue`, so when the
kernel kills one terminal's child (a compiler, say), the server and every other terminal keep running.
If the server itself is killed, `Restart=always` brings it back and the terminals are restored as under
Restarts. `shed install --force` rewrites a unit from before this policy and reloads it.

With the job installed, `--autostart` starts the job (`systemctl --user start dev.shed.serve.service`,
`launchctl kickstart`) and waits for its socket; it never starts a server of its own. `shed doctor`
flags a server that answers while the job is not loaded: it runs outside the job's restart policy. When it
cannot ask the service manager, it reports that error and says nothing about the server.

## Restarts

The state file keeps every terminal's name, labels, cwd, command, state and exit status, written
atomically (temp file, then rename). When the server starts again, terminals run with `keep` come back
as a shell (`$SHELL`, else `/bin/sh`) in the cwd they were started in; their task never runs again.
ACP terminals (`run --acp`) keep running while the server is down and are taken back when it starts
(see [ADR 0003](decisions/0003-acp-bridge.md)); one whose bridge ended meanwhile is `exited`. The others are
listed as `exited` with no exit status while shed ends what they left running, then `gone`. `shed hello` exits 1 when the running server is another build.

The file is written compactly at most every 500 ms, so a killed server loses at most the last half second;
it is written at once on a normal stop and before `run`, `kill` and `rm` answer. A write that failed is tried again every
500 ms. After three failures in a row such a call answers `NOT_SAVED`: its change is made, but a crash can
undo it until a later try lands. The same call again waits for that save too, so it is no success before the change is
on disk. A stop that cannot write ends with that error.

The file is a snapshot of the event log: the terminals as every change so far left them, and the `seq` the log may come
to before the next save, 2^32 past the last event. The server sends no event past the `seq` in the file, and saves it
again once half of those are used, so after a restart the log goes on past every event the last server sent, however late
its saves were. A client that asks for events `since` its last one gets a `reset` and then every event of the new
server. So does one whose `since` is ahead of the log, which only another log can have given it. A handover goes on from the exact
`seq`. A version 1 file is read once and rewritten, and the release before reads the new one. For that release, a
context window no agent reported is saved as `used` and `size` 0, and a `size` of 0 is read back as none reported. A terminal that is `gone`
(nothing of it runs) is dropped from the list with its log `$SHED_PRUNE_AFTER` seconds (default a day) after it went.

## Crash log and `/status` heartbeat

Panics in any `shed` command and unrecoverable `shed serve` errors append one JSON line to
`~/.local/state/shed/crashes.jsonl` (`$XDG_STATE_HOME/shed/crashes.jsonl` when set, or
`<dir>/crashes.jsonl` with `--dir`) with `kind` (`panic` or `fatal`), `at` (RFC 3339 UTC), `version`,
`fingerprint`, `title` and `detail`.

The user's own `shed serve` answers `GET http://127.0.0.1:7870/status` with a JSON heartbeat: `service`
(`shed`), `version`, `started_at` (RFC 3339 UTC) and `crashed`. `SHED_STATUS_PORT` sets another port,
and `0` turns the heartbeat off. A `--dir` server has no heartbeat unless that variable names a port.
While the port is taken, for example during a handover, serve tries again every second.
