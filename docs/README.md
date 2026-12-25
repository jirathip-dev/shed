# shed docs

This folder is shed's wiki: one source, reviewed in pull requests like the code, and rendered by GitLab and
GitHub alike. There is no separate wiki. The project lives at [gitlab.com/guyjrt/shed](https://gitlab.com/guyjrt/shed);
start with the [README](../README.md). The link lists below are built from each page's first line by `just generate`;
a new folder of pages needs its own section here.

## Start here

What shed is, how it is built, and how to run it.

<!-- pages: architecture.md service.md self-update.md releases/install.md logo.md -->
- [Architecture](architecture.md)
- [Running shed serve as a user job](service.md)
- [Self-update (#161, #638)](self-update.md)
- [A manual install](releases/install.md)
- [Logo](logo.md)
<!-- /pages -->

## ACP agents

Agents over the Agent Client Protocol: install, run, approve, hibernate, resume.

<!-- pages: acp/README.md acp/*.md -->
- [ACP agents](acp/README.md)
- [The agents list and session timings](acp/agents-list.md)
- [A command's output](acp/command-output.md)
- [Hibernation](acp/hibernation.md)
- [How it works](acp/how-it-works.md)
- [Install an agent](acp/install.md)
- [Lane states](acp/lane-states.md)
- [MCP servers and slash commands](acp/mcp.md)
- [The model that answered](acp/model-used.md)
- [A persona's own config folder](acp/persona-folders.md)
- [Prompt cache](acp/prompt-cache.md)
- [Provider records](acp/provider-records.md)
- [Questions from an agent](acp/questions.md)
- [Record keys](acp/record-keys.md)
- [Recorded turns: replay fixtures](acp/replay.md)
- [Run one](acp/run.md)
- [Session options](acp/session-options.md)
- [Session picks](acp/session-picks.md)
- [Session setup](acp/session-setup.md)
- [A message into the running turn](acp/steer.md)
- [The stream driver](acp/stream-driver.md)
- [The tests' agent and their clock](acp/test-agent.md)
- [One tools list for every agent](acp/tools.md)
- [ACP v2](acp/v2.md)
- [Warm sessions](acp/warm-sessions.md)
<!-- /pages -->

## Reporting state

How a PTY program or its hooks report state.

<!-- pages: hooks.md -->
- [Reporting state from hooks](hooks.md)
<!-- /pages -->

## Accounts

Several accounts per provider, logins, usage limits and the token proxy.

<!-- pages: accounts/*.md -->
- [A run on an account](accounts/accounts.md)
- [Balance](accounts/balance.md)
- [Caller name A/B: `sdk-ts` against `shed`](accounts/caller-ab.md)
- [`auto` and the switch on a limit](accounts/choice.md)
- [Drift](accounts/drift.md)
- [Usage limits](accounts/limits.md)
- [Redaction](accounts/redaction.md)
- [Remote login](accounts/remote-login.md)
- [Spend](accounts/spend.md)
- [Reading the status and the usage](accounts/status-read.md)
- [The account store and its lifecycle](accounts/store.md)
- [The token proxy: a run on another machine with a per-run key](accounts/token-proxy.md)
<!-- /pages -->

## Scripting

Many calls in one round trip.

<!-- pages: script.md -->
- [Scripting: `shed script`](script.md)
<!-- /pages -->

## Machines and hosts

Other hosts over SSH, installs, secrets and the sandbox.

<!-- pages: hosts/machines.md hosts/*.md -->
- [Remote machines](hosts/machines.md)
- [Cloud lanes: throwaway VMs with zero credentials on the machine](hosts/cloud.md)
- [Installs (#345)](hosts/installs.md)
- [The sandbox: `run`'s and `exec`'s `sandbox`](hosts/sandbox.md)
- [Secrets: the shed-secrets crate and shed's own](hosts/secrets.md)
- [Slots: a line of heavy commands on each machine](hosts/slots.md)
<!-- /pages -->

## Protocol

The socket API every client uses, the CLI included.

<!-- pages: protocol.md flows.md -->
- [shed protocol](protocol.md)
- [Flows](flows.md)
<!-- /pages -->

## Commands

One page per command; [All commands](commands.md) is the table built from these.

<!-- pages: commands.md commands/*.md -->
- [All commands](commands.md)
- [`shed account add|ls|login|answer|status|rm|use|set`](commands/account.md)
- [`shed agents [add|rm|sessions]`, `shed run --acp <agent>`, `shed approve`, `shed answer`, `shed cancel`, `shed model`](commands/agents.md)
- [`shed attach <t>`](commands/attach.md)
- [`shed code grep|find|outline [--on M]`](commands/code.md)
- [`shed events [--label k=v] [--since N]`](commands/events.md)
- [`shed exec [--on M] [--cwd D] [--timeout S] [-i] -- CMD…` / `shed file read|write [--on M] PATH`](commands/exec.md)
- [`shed flow report [--since 7d]`](commands/flow.md)
- [`shed get <t>`](commands/get.md)
- [`shed hello` / `shed connect [--autostart]`](commands/hello.md)
- [`shed install [--force]` / `shed uninstall` / `shed doctor`](commands/install.md)
- [`shed kill <t>` / `shed rm <t>`](commands/kill.md)
- [`shed ls [--label k=v] [--parent T] [--json]`](commands/ls.md)
- [`shed --on <machine> …` / `shed machine add|ls|rm`](commands/machine.md)
- [`shed machine stats [--on M] [--since T]`](commands/machine-stats.md)
- [`shed mcp ls|add|enable|disable|rm`](commands/mcp.md)
- [`shed models ls [--agent <id>] [--account <name>]`](commands/models.md)
- [`shed proxy keys|revoke`](commands/proxy.md)
- [`shed read <t> [--lines N] [--screen|--history] [--events] [--before N]`](commands/read.md)
- [`shed run [--name N] [--id ID] [--replace] [--label k=v…] [--cwd D] [--keep] [--size RxC] [--mem-max SIZE] -- <cmd…>`](commands/run.md)
- [`shed script [--on M] (-f FILE | -) [--check] [--timeout S] [--role R]`](commands/script.md)
- [`shed secret set|ls|rm`](commands/secret.md)
- [`shed self-update [--dry-run] [--pause|--resume]` / `shed install ls`](commands/self-update.md)
- [`shed send <t> <text> [--no-paste] [--no-enter] [--draft-wait S] [--steer]` / `shed keys <t> enter esc ctrl+c…`](commands/send.md)
- [`shed serve`](commands/serve.md)
- [`shed skill --to DIR` / `shed skill ls [--from DIR]` / `shed skill read NAME [--from DIR]` / `shed schema`](commands/skill.md)
- [`shed slot run <kind> [--wait 30m] [--late run|fail] [--holder NAME] -- <cmd…>` / `shed slot ls [--on M]`](commands/slot.md)
- [`shed state <t> working|blocked|done|error [--note TEXT]`](commands/state.md)
- [`shed tools check --agent <ID> [--cwd D] [--no-default-mcp | --trust-project] [FILE]`](commands/tools.md)
- [`shed top [<t> [--full]]`](commands/top.md)
- [`shed wait [<t>] [--until STATE…] [--kind K] [--children all|any] [--output RE] [--timeout S]`](commands/wait.md)
- [`shed watch [--label k=v]`](commands/watch.md)
<!-- /pages -->

## Releases

How shed is built, signed and published.

<!-- pages: releases/README.md releases/*.md release/*.md -->
- [Releases (#160)](releases/README.md)
- [Publishing a sha by hand (#356)](releases/by-hand.md)
- [Client releases (#267)](releases/client.md)
- [crates.io releases (#640, #673, #675, #691)](releases/crates.md)
- [GitHub releases and nightly (#757)](releases/github.md)
- [The release pipeline (#600)](releases/pipeline.md)
- [Secrets](releases/secrets.md)
- [History cleanup before the GitLab mirror goes public (#639)](release/history-cleanup.md)
<!-- /pages -->

## Development

CI, benchmarks, and short records of each real choice, in [decisions/](decisions/).

<!-- pages: ci.md bench.md decisions/*.md -->
- [CI](ci.md)
- [Benches](bench.md)
- [0001: Workspace layout](decisions/0001-workspace-layout.md)
- [0002: PTY and VT parser crates](decisions/0002-pty-and-vt-crates.md)
- [0003: ACP agents through a bridge in an ordinary terminal](decisions/0003-acp-bridge.md)
- [0004: The server on one tokio runtime](decisions/0004-tokio.md)
- [0005: Codex goes to the stream driver on `codex exec --json`; no app-server bridge](decisions/0005-codex-app-server.md)
- [0006: Claude stays on the ACP adapter; drop `npx`, no direct bridge](decisions/0006-claude-direct.md)
- [Idle wakes: cache-read vs cache-write cost, and whether to compact before the cache goes cold](decisions/idle-cache-cost.md)
- [Seed-session count: how often sessions fill their context and lanes die from context or limits](decisions/seed-session-count.md)
<!-- /pages -->

## Architecture records

The design behind each larger change: an overview, its ADR and its shapes.

<!-- pages: architecture/*/README.md architecture/**/*.md design/**/*.md -->
- [Accounts, login, the token proxy and usage in shed (#256)](architecture/accounts/README.md)
- [Agent drivers: the lane core shed owns, and what a provider adds (#172)](architecture/agent-drivers/README.md)
- [Code search: `code.grep`, `code.find`, `code.outline` (#193)](architecture/code-search/README.md)
- [Harness know-how in the agent records (#676)](architecture/harness-know-how/README.md)
- [Hosts, VMs, installs, secrets and process limits in shed (#259)](architecture/hosts/README.md)
- [Hotspots, week of 2026-11-16: a row is a file (#246)](architecture/hotspots-2026-11-16/README.md)
- [Hotspots, week of 2026-11-23: the lists the last split left by hand (#424)](architecture/hotspots-2026-11-23/README.md)
- [Hotspots, week of 2026-11-30: the approved plan was not built, and 11 new files (#491)](architecture/hotspots-2026-11-30/README.md)
- [Hotspots, second report of the week of 2026-11-30: 10 files in open PRs, 7 new (#646)](architecture/hotspots-2026-12-05/README.md)
- [Hotspots, week of 2026-12-07: the README is a front page, the docs index is built (#678)](architecture/hotspots-2026-12-07/README.md)
- [Hotspots, week of 2026-12-14: the crate list is cargo's, ACP types a file per method (#745)](architecture/hotspots-2026-12-14/README.md)
- [Hotspots, week of 2026-11-09: one file per domain, not one per layer](architecture/hotspots-by-domain/README.md)
- [A lane's order: the run reaches the lane as one typed value (#445)](architecture/lane-order/README.md)
- [Script: shed's own code mode (#192)](architecture/script/README.md)
- [Self-update and the serve handover (#161)](architecture/self-update-handover/README.md)
- [shed-client and the provider catalog (#191)](architecture/shed-client/README.md)
- [Skills: the `shed-skills` crate and `shed skill ls|read` (#671)](architecture/skills/README.md)
- [One transition table drives every shed flow (#309)](architecture/state-table/README.md)
- [ADR: accounts, login, the token proxy and usage are shed's (#256)](architecture/accounts/adr.md)
- [The security model](architecture/accounts/security.md)
- [Shapes: accounts, tokens, keys, the record's new tables, the changed API types](architecture/accounts/shapes.md)
- [ADR: shed owns sessions, history and resume; agents plug in as drivers (#172)](architecture/agent-drivers/adr.md)
- [ADR: shed's own code search, in two leaf crates (#193)](architecture/code-search/adr.md)
- [Spike: shed-pattern on the regex crate (#857)](architecture/code-search/bench/regex-spike.md)
- [Code search bench results](architecture/code-search/bench/results.md)
- [ADR: per-harness know-how is data in the agent record, read by two functions (#676)](architecture/harness-know-how/adr.md)
- [ADR: hosts, VMs, installs, secrets and process limits are shed's; the policy stays in the orchestrator and cooee (#259)](architecture/hosts/adr.md)
- [The security model](architecture/hosts/security.md)
- [Shapes: installs, VMs, secrets, slots, the sandbox, balances](architecture/hosts/shapes.md)
- [ADR: hotspots week of 2026-11-16: a row is a file (#246)](architecture/hotspots-2026-11-16/adr.md)
- [Boundaries: who may call whom](architecture/hotspots-2026-11-16/boundaries.md)
- [Shapes: the row files, the collected tables and the layouts](architecture/hotspots-2026-11-16/shapes.md)
- [ADR: hotspots week of 2026-11-23: the lists the last split left by hand (#424)](architecture/hotspots-2026-11-23/adr.md)
- [Boundaries: who may call whom (#424)](architecture/hotspots-2026-11-23/boundaries.md)
- [Shapes: row files, what the build writes, and the file maps (#424)](architecture/hotspots-2026-11-23/shapes.md)
- [ADR: hotspots week of 2026-11-30: the approved plan was not built, and 11 new files (#491)](architecture/hotspots-2026-11-30/adr.md)
- [Boundaries: who may call whom (#491)](architecture/hotspots-2026-11-30/boundaries.md)
- [Shapes: the new rows, the test and doc folders, and what changed in the file maps (#491)](architecture/hotspots-2026-11-30/shapes.md)
- [ADR: hotspots, second report of the week of 2026-11-30: 10 files in open PRs, 7 new (#646)](architecture/hotspots-2026-12-05/adr.md)
- [Shapes: file maps, signatures and who may call whom (#646)](architecture/hotspots-2026-12-05/shapes.md)
- [ADR: hotspots week of 2026-12-07: the README is a front page, the docs index is built (#678)](architecture/hotspots-2026-12-07/adr.md)
- [Shapes: the index's blocks, the script's contract and who may call whom (#678)](architecture/hotspots-2026-12-07/shapes.md)
- [ADR: hotspots week of 2026-12-14: the crate list is cargo's, ACP types a file per method (#745)](architecture/hotspots-2026-12-14/adr.md)
- [Shapes and boundaries (#745)](architecture/hotspots-2026-12-14/shapes.md)
- [ADR: cool the hot files by domain, not by layer](architecture/hotspots-by-domain/adr.md)
- [ADR: a lane's order: the run reaches the lane as one typed value (#445)](architecture/lane-order/adr.md)
- [ADR: scripts in a JavaScript subset, on shed's own machine, behind a guard (#192)](architecture/script/adr.md)
- [Spike: scripts on an embedded engine (#857)](architecture/script/engine-spike.md)
- [ADR: self-update from main's releases, and a serve handover that keeps the terminals (#161)](architecture/self-update-handover/adr.md)
- [ADR: one shed client and one provider catalog, both shed's (#191)](architecture/shed-client/adr.md)
- [ADR: skills are a leaf crate in shed; a repo's skills are `<repo>/.agents/skills/` at its root (#671)](architecture/skills/adr.md)
- [ADR: one transition table drives every shed flow (#309)](architecture/state-table/adr.md)
- [Shapes (#309)](architecture/state-table/shapes.md)
- [The facts and every flow's table (#309)](architecture/state-table/tables.md)
- [The logo mockups (#660)](design/logo/README.md)
- [shed-server on one tokio runtime (#42)](design/tokio-server/README.md)
<!-- /pages -->

## Trials and smoke runs

Dated notes from manual runs.

<!-- pages: trials/*.md acp/smoke/*.md -->
- [Trial: jcode, Pi and OpenCode as ACP agents on a DeepSeek key (#375)](trials/2026-11-api-agents.md)
- [Manual smoke (owner's machine)](acp/smoke/2026-11-05-plan-login.md)
- [Cache share smoke (2026-11-17)](acp/smoke/2026-11-17-cache-share.md)
<!-- /pages -->

The protocol as a machine-readable schema: [shed.openrpc.json](shed.openrpc.json).
