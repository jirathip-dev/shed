- `shed send --steer` puts a message into the turn an ACP agent is running, so Codex, like Claude, reads it while it
  works; without the flag, `send` is as before. A client sets `steer` on `send` and gets a `steer` event that says what
  became of the message: `joined` the turn, `new_turn` when none could take it, or `failed` with the reason. shed never
  sends it twice. A session's `capabilities.steer` is now `true` for each agent that announces it (`_session/steering`);
  for any other the send is refused. Update the server with the client (#944).
