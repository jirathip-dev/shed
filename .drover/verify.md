# Verify recipe: shed

shed has no web UI and opens no TCP port: it is one binary, a CLI client and `shed serve`, a server on a Unix
socket. Verify drives a private server in its own state folder (`--dir`), never the host's own shed (its launchd or
systemd job and its terminals stay untouched). `$DROVER_PORT` is not used. The "screens" are terminal screens:
`shed ls`/`get`/`read` output and the `shed watch` TUI, captured as text.

Run every block from the checkout's root in one shell; `V` is the lane's own folder.

## Launch

```sh
V="$DROVER_SCRATCH_TARGET/verify"; mkdir -p "$V/state"
cargo build -p shed-cli > "$V/build.log" 2>&1; echo "build exit=$?"
SHED="$(cargo metadata --format-version 1 --no-deps | python3 -c 'import json,sys;print(json.load(sys.stdin)["target_directory"])')/debug/shed"
D="$V/state"
"$SHED" --dir "$D" serve > "$V/serve.log" 2>&1 &
echo $! > "$V/serve.pid"
timeout 10 sh -c "until grep -q '^shed ready ' '$V/serve.log'; do sleep 0.2; done"; echo "ready exit=$?"
```

Ready signal: `serve.log` has the line `shed ready <version> (<git sha>) <socket path>`, and the sha is the
checked-out head's (`git rev-parse --short HEAD`).

Teardown (always, pass or fail):

```sh
kill "$(cat "$V/serve.pid")"; sleep 1
kill -0 "$(cat "$V/serve.pid")" 2>/dev/null && echo "server still running" || echo "server gone"
rm -rf "${V:?}/state"
```

Ending the server ends every terminal it started.

## Doctor

```sh
"$SHED" --dir "$D" hello; echo "exit=$?"
"$SHED" --dir "$D" ls --json; echo "exit=$?"
```

Pass: `hello` prints `shed <version> (<head sha>)` and exits 0, `ls --json` prints `[]` and exits 0. Not
`shed doctor`: it checks the host's service job and log, not this private server.

## Drive

Every command takes `--dir "$D"`; `--json` gives machine-readable output.

```sh
"$SHED" --dir "$D" run --name demo --label verify=1 -- sh -c 'echo hello-verify; exec sh'
"$SHED" --dir "$D" ls
"$SHED" --dir "$D" send demo 'echo sent-line'
"$SHED" --dir "$D" keys demo Enter
sleep 1; "$SHED" --dir "$D" read demo --lines 5
"$SHED" --dir "$D" state demo done --note verified
"$SHED" --dir "$D" wait demo --until done --timeout 5
"$SHED" --dir "$D" --json get demo
timeout 3 "$SHED" --dir "$D" events --since 0
printf 'const t = await shed.ls({})\nreturn t.map((x) => x.name)\n' | "$SHED" --dir "$D" script -
"$SHED" --dir "$D" run --name watch-wide --size 50x200 -- "$SHED" --dir "$D" watch
"$SHED" --dir "$D" run --name watch-narrow --size 50x48 -- "$SHED" --dir "$D" watch
sleep 2
"$SHED" --dir "$D" keys watch-wide Down
"$SHED" --dir "$D" send --no-enter watch-wide /demo
"$SHED" --dir "$D" keys watch-narrow q
sleep 1; "$SHED" --dir "$D" ls
"$SHED" --dir "$D" kill demo
"$SHED" --dir "$D" kill watch-wide
"$SHED" --dir "$D" rm demo
"$SHED" --dir "$D" rm watch-wide
"$SHED" --dir "$D" rm watch-narrow
"$SHED" --dir "$D" ls --json
```

Expected: `run` prints the terminal's name; `read` shows `hello-verify` and `sent-line`; `wait` prints `demo done`;
`get` has `"reported":{"state":"done","note":"verified",...}`; `events` prints `started` and `state` lines, then is
cut by `timeout` (exit 124, it streams); `script` prints the names and `[1 calls, N ms]`; after `q` the `ls` row of
`watch-narrow` is `exited 0`; `kill` prints `<name> exited <code>`; `rm` prints `<name> removed`; the last `ls --json`
is `[]`. Every other command exits 0.

## Evidence

- Screens: the `shed watch` TUI read as text, wide (200 columns, the 1440 px stand-in) and narrow (48 columns, the
  390 px stand-in), taken after the two `watch` terminals start:

  ```sh
  "$SHED" --dir "$D" read watch-wide --screen > "$V/screen-watch-1440.txt"
  "$SHED" --dir "$D" read watch-narrow --screen > "$V/screen-watch-390.txt"
  ```

  The wide screen shows the terminal list beside the selected terminal's preview (`demo · done · verified`); the
  narrow one shows the list only. There is no browser page, so no `.verify-browser.mjs` run and no PNG.
- Transcript: each block's output appended to `$V/verify.log` (`{ …; } >> "$V/verify.log" 2>&1`), with the server's
  own output in `$V/serve.log` and the build's in `$V/build.log`.
- Exit codes: record each command's `$?`; all 0 except `timeout … events` (124).

## Known noise

- `shed serve: no inside socket: path must be shorter than SUN_LEN`: the lane's long `--dir` path is over the Unix
  socket length for the sandbox's inside socket; the main socket and every command above still work.
- `shed.sock`, `proxy.sock` and `state.lock` left in `$D` after `kill`: removed by the teardown's `rm`.

## Feature map

| Feature | How to reach it |
| --- | --- |
| Server and handshake | Launch, then `hello` |
| Terminal list | `ls` (`--json`, `--label k=v`) |
| Start a terminal | `run --name N [--label k=v] [--size RxC] -- <cmd>` |
| Type into it | `send N 'text'` (Enter after unless `--no-enter`), `keys N Enter\|Down\|q…` |
| Its screen | `read N --lines K`, `read N --screen` |
| Reported state | `state N working\|blocked\|done\|error [--note]`, then `get N`, `wait N --until STATE` |
| Event stream | `events --since 0` |
| Scripts | `script -` with a program on stdin |
| Live TUI | `watch` inside a `run` terminal, read with `read --screen`; `/` filters, `q` quits |
| End and remove | `kill N`, then `rm N` (one name each) |
