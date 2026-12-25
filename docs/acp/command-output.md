# A command's output

A command's (`execute`) `completed` or `failed` `tool_call` event has its `output`, what the command printed, next to
its `exit_code`, so a client can show why a test failed without asking the agent.

```sh
shed events --since 0 | jq -c 'select(.output) | {title, exit_code, output}'
# {"title":"cargo test","exit_code":101,"output":{"text":"…test result: FAILED. 11 passed; 1 failed","cut":20480}}
```

- `text` is the end of the output, at most 8 KiB (8,192 bytes) of UTF-8, and starts at a whole character. `cut` is how
  many bytes shed left out before it, and is absent when it left out none. An agent may shorten the output itself
  first; its own note of that is in `text`, and `cut` does not count it.
- `text` is as the agent gives it, without the line ends after the last line. It can hold terminal escapes, so a client
  cleans it before it draws it. An agent can also put its own words there, such as why it refused the command.
- The field is absent on every other update and for every other kind of tool, when the command printed nothing (or only
  white space), and when the agent gives nothing.
- It means the same on ACP and on the [stream driver](stream-driver.md).

## Where it is kept

It is sent live and never written to disk. The server's event log holds it in memory with the last 4,096 events, so a
client that reconnects with `since` still gets it, and it is gone when the server stops. The session's transcript does
not have it, so `shed read --events` and a resumed session's history show the call and its `exit_code` only.

A command can print a secret, and nothing redacts `output`: a pattern would miss some secrets and would hide hashes and
ids a person needs to read. Any client that may read the events can read it, as it can read a reply. In a terminal shed
marks `redacted`, it is masked like every other event text.

## How an agent gives it

By default it is the `content` text of the call's last update, which is ACP's own place for it. An agent that does
something else says so in its record's `[command_output]` table, with no change to shared code:

```toml
[command_output]
pieces = ["terminal_output_delta"]   # `_meta` keys whose `data` is the next piece, sent while the command runs
whole = ["terminal_output"]          # `_meta` keys whose `data` is the whole output so far
fenced = true                        # its `content` text is wrapped in a Markdown code fence
exit_line = "Exit code "             # it puts this and the exit code above a failed command's output itself
```

An `exit_line` is taken out of `text`, and gives the `exit_code` when the agent says it nowhere else. shed keeps at most
32 KiB of a running command's output while it adds up the pieces, and an update that only brings a piece is no event.

shed declares no `terminal_output` client capability. The records above hold for a client that does, too. Read in the
adapters shed installs, on 2026-12-25:

| Agent | Without the capability (shed) | With `_meta.terminal_output: true` |
|---|---|---|
| Claude (`claude-agent-acp` 0.119.2) | fenced `content` when the command ends, with an `Exit code N` line when it failed | the whole output in `_meta.terminal_output`, the exit code in `_meta.terminal_exit` |
| Codex (`codex-acp` 2.13.0) | pieces in `_meta.terminal_output_delta` while the command runs, the exit code in `_meta.terminal_exit` | the same pieces in `_meta.terminal_output` |

The other agents have no table, so what they put in `content` is shown.
