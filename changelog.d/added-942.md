- A command's (`execute`) `completed` or `failed` `tool_call` event now has its `output`: the last 8 KiB of what the
  command printed, as `text`, with `cut`, the bytes left out before it, when it was longer. It means the same on ACP and
  on the stream driver, and is absent when the command printed nothing or the agent gives nothing. It is only sent live:
  the server's event log in memory has it for a client that reconnects with `since`, a transcript never does. A provider
  record's `[command_output]` table says how an agent gives it. A failed Claude command on ACP now has its `exit_code`
  too, and Codex's pieces of a running command's output are no longer empty `tool_call` events (#942).
