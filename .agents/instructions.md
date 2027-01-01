# shed

`shed` is a headless Rust runtime and CLI for running ACP agents and PTY terminals side by side over a JSON-RPC Unix socket.
One binary (`crates/shed`) is backed by `crates/shed-commands`, `crates/shed-server`, `crates/shed-core`, `crates/shed-proto` and supporting crates.

## Layout

- `crates/` — the Rust workspace crates.
- `docs/` — architecture, protocol, command, subsystem, CI and release docs.
- `scripts/` — generation, test budget, benchmark and check scripts; `ci/` — soak and CI config.
- `.drover/` — rules, architecture boundaries, gate tiers, doc map and live verify recipe.
- `.gatekeeper/` — pinned gatekeeper runner, config and local gates.
- `skill/` — distributed user skills (`script`, `shed-client`), not repo agent skills.

## Commands

- Targeted tests: `cargo nextest run -p <crate> <filter>` (CI runs the full `just check` and `just test`).
- Format: `cargo fmt`; one cheap gate: `./.gatekeeper/run check --gate <id>`.
- Rustdoc: `RUSTDOCFLAGS='-D warnings' cargo doc --workspace --no-deps --locked`.
- Generated files: `just generate`, then commit what it writes.
- Live CLI/server/TUI verify: `.drover/verify.md` (a private `--dir` server, never the host's shed).

## More

- `.drover/rules.md` — the enforced "don't X" rules.
- `.drover/docs.md` — the docs you may trust.
- `.agents/skills/` — on-demand runbooks when present: `shed skill ls`.
