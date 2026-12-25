- `shed send --draft-wait` now works on an ACP lane as on a PTY terminal: it sets how long a person's unsent line may
  hold the send, and `0` sends at once. It was ignored there, so the send always waited the default 60 s. A prompt sent
  over an unsent line is now a turn of its own, and the line stays as the person left it. A send that is refused leaves
  the lane's `reported` and `flow` as they were, so a sleeping lane is not called stuck: the server moves both only as
  it writes the prompt. Update the server with the client: a 0.4.0 server does not report `working` itself, so
  `shed wait --until done` right after a send to one can, rarely, match the turn before (#927).
