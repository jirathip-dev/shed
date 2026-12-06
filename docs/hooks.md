# Reporting state from hooks

An ACP agent's state comes from the protocol itself ([acp/how-it-works.md](acp/how-it-works.md)). A program in a
plain PTY terminal reports its own, usually from its harness's hooks (a hook that runs when a turn starts, when it
asks for permission, when it stops). shed stores the last report, streams it as a `state` event and lets
`shed wait --until` block on it; nothing is guessed from the screen.

## From a hook: `shed state`

Every terminal's program gets `$SHED` set to its terminal's name, so a hook inside it needs no name:

```sh
shed state working                       # a turn started
shed state blocked --note "approve rm?"  # it waits for a person
shed state done --note "tests pass"      # the turn ended
shed state error --note "build failed"
shed state build done                    # another terminal, by name
```

The states are `working`, `blocked`, `done` and `error`, with an optional `--note`. A call waits at most
`$SHED_STATE_TIMEOUT` seconds (default 2) for the server, so a hook never hangs its agent. In a
[sandboxed](hosts/sandbox.md) terminal `$SHED_SOCKET` points at the socket the sandbox may reach, which the CLI
honours.

## From the program's output: OSC 7501

A program that writes to its terminal can report without a process of its own: it prints
`ESC ] 7501 ; state=<s>[;note=<n>] BEL`, which shed takes off the stream before the screen sees it. The full
grammar (the Program Status Protocol, revision 0.4: `idle` and `clear`, `id` records, `kind`, `progress`, `app`,
base64 `title` and `msg`, and the `ESC ] 7501 ; ?` probe) is under `state` in [protocol.md](protocol.md).

```sh
printf '\033]7501;state=working\007'
printf '\033]7501;state=done;note=ok\007'
```

## No hooks at all

`shed run --idle-after S` reports `idle` after `S` seconds with no output, until the program reports a state of
its own. It is a fallback for programs that report nothing.

## Reading it back

```sh
shed ls                                   # STATE column: the last report and its note
shed wait build --until done error        # blocks until the state matches; no polling
shed events --label task=42               # `state` events as JSON lines
```
