- A terminal carries its run's `id` and its `flow`: `starting`, `running`, `asleep`, `done`, `exited` (shed is
  ending what its program left) or `gone` (nothing of it runs), with `since`, the row that put it there and
  `stuck` when a row gave up. Every change is a `flow` event and every escalation a `stuck` event. `run` takes
  `id` (the same id again answers the same run) and `replace` (`shed run --replace`: take the name from an
  `exited` or `gone` holder in the same call). `NAME_TAKEN` and `STILL_RUNNING` name the holder's state and run
  id, in the message and in `data`. Protocol 10 (#718).
