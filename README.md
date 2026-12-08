# <img src="assets/logo/shed.svg" width="48" height="48" alt=""> shed

**A shed out back where your agents work: no UI, just a quiet place to run them side by side over ACP, with any harness. Build your own app on top, as cooee does.**

shed is a headless engine for running many agents side by side (any agent, not only coding ones) and a runtime
to build apps on. It does the job of an agent workspace app or an agent multiplexer with no UI of its own: a
CLI, a script or your own app drives it. Plain PTY terminals run everything else, so it is a scriptable tmux too.

> **0.x:** the CLI and protocol may break between minors; client and server must match.
> Platforms: macOS and Linux (Linux is tested less). Related: [cooee](https://gitlab.com/guyjrt/cooee), the bird on the logo, builds on shed.

## Why shed

- **ACP first, not screen scraping.** Agents run over the [Agent Client Protocol](https://agentclientprotocol.com):
  prompts, tool calls, approvals and replies arrive as structured messages, so agent state is exact and it is
  lighter: an idle agent hibernates and wakes on the next prompt.
- **Bring your own agent.** Any ACP-speaking harness plugs in: `shed agents add <id>` installs one from the ACP
  registry (the Claude Code, Codex and Gemini adapters are tested today), a small TOML record adds your own.
- **Built to build on.** A JSON-RPC socket with an [OpenRPC schema](docs/shed.openrpc.json), a Rust client crate,
  an event stream and `shed script`: many dependent calls in one round trip.
- **Many agents, accounts and machines.** Labels, `ls`, `wait` and `events` filter your sessions; several accounts
  per provider; `--on <machine>` runs any command on another host over SSH.
- **A headless tmux for everything else.** `shed run -- <cmd>` keeps any program in a PTY that outlives you; it
  reports its state from a hook ([docs/hooks.md](docs/hooks.md)).
- **Keeps itself current.** Installed as a user service, shed follows its signed releases and hands running
  sessions over to the new build without stopping them.

## Goals

- One small, fast runtime under many agents: start, prompt, approve, wait, read, stop.
- Exact agent state from the protocol, not from guessing at a screen.
- Everything is an API: the CLI is a thin client of the same socket your app uses.

## Non-goals

- No TUI, layouts or plugins.
- No agent orchestration.
- No Windows.
- No cloud service.

## Install

The recommended install is a [release](https://gitlab.com/guyjrt/shed/-/releases)'s signed binary (Apple silicon macOS
today; check it as [docs/releases/install.md](docs/releases/install.md) shows), kept current by `shed self-update`. Or
build it from crates.io's source with Rust 1.97 or newer; the package is `shed-cli`, the program `shed`, and nothing
checks a signature on it:

```sh
cargo install --locked shed-cli
shed install   # run the server as a user job (launchd or systemd), with signed self-update
```

## A short tour

```sh
shed agents add claude-acp                      # install an ACP agent from the registry
shed run --acp claude-acp --name fix --cwd ~/src/app --label task=42
shed send fix "Fix the failing test in src/parse.rs"
shed wait fix --until done waiting-approval     # the server blocks; nothing polls
shed approve fix allow_once                     # answer the permission request
shed read fix                                   # the transcript: prompts, tool calls, replies
shed events                                     # every start, state change and exit as JSON lines
shed run --name build -- make test              # any program, in a PTY
shed --on box ls                                # the same on another machine
```

Every command: [docs/commands.md](docs/commands.md). Everything else: [docs/README.md](docs/README.md).

## Contributing

Issues are welcome; pull requests are by invitation ([CONTRIBUTING.md](CONTRIBUTING.md)). Security reports:
[SECURITY.md](SECURITY.md).

## License

Licensed under either of [Apache License, Version 2.0](LICENSE-APACHE) or [MIT license](LICENSE-MIT) at your
option (`MIT OR Apache-2.0`).
