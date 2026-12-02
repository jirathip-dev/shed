`shed --on <machine> …` / `shed machine add|ls|rm`

The same commands on another host over SSH (key login only).
The server holds a link to each machine, so its terminals also show as `<machine>/<name>` in `ls` and `events` and take `get`, `read`, `send`, `keys`, `kill`, `wait`, `approve` and `cancel`, and `--on <machine> run --acp` starts an agent installed there; `machine ls --json` shows each link.
Links go one hop: a server answers another's link with its own terminals and events only, never what it holds from its links, and routes no call on, so two machines may link each other and each sees only the other's own.
