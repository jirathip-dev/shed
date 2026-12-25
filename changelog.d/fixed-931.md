- A lane started with `--effort` now runs at that effort and shows it. The Claude and Codex adapters do not read the
  effort from their command line, so a lane ran at the agent's default whatever was asked, and `shed get`, `shed ls` and
  the `session` event showed `default` or another level. shed now also sets the effort in the ACP session, for every
  agent that offers it there, and again when the session is loaded after a sleep or a restart (#931).
