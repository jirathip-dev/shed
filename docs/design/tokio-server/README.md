# shed-server on one tokio runtime (#42)

Decisions (approved by the owner; the lasting record is [decision 0004](../../decisions/0004-tokio.md)):

- Connections, streams, terminal watchers and samplers become tasks on one multi-thread runtime with at most 4 workers.
- PTY reads stay on one plain thread per terminal: not `spawn_blocking` (it would pin the short-job pool), not `AsyncFd` (it needs a non-blocking master).
- shed-core takes tokio's `sync` and `time` only; `wait_until` becomes async on a `watch`.
- Event fan-out moves to one shared log that subscriber tasks drain in batches: one push per event, one write per wake.
- The ACP bridge loses its two glue threads and stays on a current-thread runtime.
- The CLI stays on threads and the sync client; slow subscribers keep unbounded retention, shared.
- One PR in five green commits; the only new crate is `socket2`, pulled in by tokio's `net` feature.

The mockup (HTML) and its 1440 and 390 renders live in history at
`a10e7870cc588f2468e868db2b3cec5ec253974a:docs/design/tokio-server/`.
