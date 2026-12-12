# shed

`shed` is a headless Rust runtime and CLI for running ACP agents and PTY terminals side by side over a JSON-RPC Unix socket.
The workspace ships one binary (`crates/shed`) backed by `crates/shed-server`, `crates/shed-core`, `crates/shed-proto`, and supporting crates under `crates/`.

## Layout

- `crates/` — Rust workspace crates (`shed` CLI binary, `shed-server`, `shed-core`, `shed-proto`, and supporting crates).
- `docs/` — architecture, protocol, command, subsystem, CI, and release docs.
- `scripts/` — generation, test budget, benchmark, and check scripts.
- `ci/` — soak and CI configuration.
- `.drover/` — repo rules, architecture boundaries, gate tiers, doc map, and live verify recipe.
- `.gatekeeper/` — pinned gatekeeper runner, config, and local gate definitions.
- `skill/` — distributed user skills (`script` and `shed-client`), separate from repo agent skills in `.agents/skills/`.

## Commands

- Targeted Rust tests: `cargo test -p <crate> <filter>` or `cargo nextest run -p <crate> <filter>` (drover lanes run targeted tests locally; CI runs full `just check` / `./.gatekeeper/run check` and `just test` / `scripts/budget.py`).
- Format & rustdoc: `cargo fmt`, `RUSTDOCFLAGS='-D warnings' cargo doc --workspace --no-deps --locked` (CI `local/doc`).
- Generated files: run `just generate` (`scripts/generate.sh`) for `CHANGELOG.md`, `docs/protocol.md`, `docs/shed.openrpc.json`, `docs/flows.md`, `docs/commands.md`, `docs/README.md`, `skill/script/methods.md`, `crates/shed/tests/golden/**`, and `Cargo.lock` (see `.drover/arch.toml`) — never hand-edit generated files.
- Live CLI/server/TUI verify: follow `.drover/verify.md` (drives a private `--dir` server, never the host's shed).

## Agent docs (4-file contract)

- `.drover/rules.md` — enforced "don't X" invariants (`<=30` lines, checked by `drover lesson-check`).
- `.drover/docs.md` — trusted doc map.
- `.agents/skills/` — on-demand repo agent runbooks when present, discoverable via `shed skill ls`.
