`shed wait [<t>] [--until STATE…] [--kind K] [--children all|any] [--output RE] [--timeout S]`

Block until the state or output matches; the server blocks, nothing polls.
`--until` takes `working`, `blocked`, `done`, `error`, `idle`, `running`, `waiting-approval`, `rate-limited` or `hibernated`, and `--kind` narrows `blocked` to `permission`, `question` or `auth`.
With `--children`, `<t>` is a parent: `all` waits until none of its children is working, `any` until the next child reports `done`, `blocked` or `error`, or exits.
Inside a terminal `<t>` defaults to `$SHED`.
