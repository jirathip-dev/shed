`shed --on <machine> …` / `shed machine add|ls|rm`

The same commands on another host over SSH (key login only).
`shed machine add --ssh-config FILE` reaches a machine with that ssh config file (`ssh -F`) in place of your own.
The server holds a link to each machine, so its terminals also show as `<machine>/<name>` in `ls` and `events` and take `get`, `read`, `send`, `keys`, `kill`, `wait`, `approve`, `answer` and `cancel`, and `--on <machine> run --acp` starts an agent installed there.
`shed machine add|rm` ask the server, the list's one writer, which writes the config file; a hand edit of the file is picked up within a minute. `shed machine ls` shows each machine's state (`added`, `up`, `offline`, `draining`, `key_changed`, `removed`), its link's, since when, and who removed it; a removed machine stays listed for 24 h.
Links go one hop: a server answers another's link with its own terminals and events only, never what it holds from its links, and routes no call on, so two machines may link each other and each sees only the other's own.
