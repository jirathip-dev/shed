# One tools list for every agent

`--tools <file>` (the `run` method's `tools`, not with `--mcp`) is the list of MCP servers and CLIs an agent
needs, the shape of the repo tools ADR (drover#2852). shed gives each server to
the agent in its own form, through its own proxy where needed, and refuses `TOOLS_MISSING` when one cannot
load. The `shed-tools` crate parses a repo's `<repo>/.agents/tools.toml` over its `.mcp.json` into this list.

```json
{
  "keys": "drover/app",
  "servers": [
    {"name": "supabase-dev", "type": "http", "url": "https://mcp.supabase.com/mcp?project_ref=dev",
     "headers": {"Authorization": {"secret": "SUPABASE_MCP_AUTH"}}, "tools": ["list_tables", "execute_sql"]},
    {"name": "files", "type": "stdio", "command": "npx", "args": ["files-mcp"], "env": {"ROOT": {"plain": "/srv"}}}
  ],
  "clis": [{"name": "deno", "min": "2.0"}]
}
```

A value is `{"secret": NAME}` (shed's store, in the `keys` scope: `shed secret set --scope drover/app NAME`),
`{"env": NAME}` (shed's own environment) or `{"plain": text}`.

## Direct or proxied

| The agent | stdio server | http server | sse server |
|---|---|---|---|
| `mcp = false` | missing | missing | missing |
| takes http (sse) | direct | direct | by its sse flag |
| does not, or unknown | direct | proxy | proxy |

The agent's flags are its record's `[capabilities]` `mcp`, `mcp_http` and `mcp_sse`, over which its last
ACP handshake wins (saved per agent in `handshakes/` beside the state file). A server with `tools` or a key
is always proxied, so the filter holds and the agent never holds a key.

The proxy is `shed mcp proxy <terminal> <server>`, a stdio server the agent starts. It asks shed over its
socket for the server with its keys read from the store at that moment (`tools.proxy`), keeps them in memory
only, then runs the stdio server or speaks streamable http or sse to it (through `curl`, the keys on its
stdin, never in arguments). `tools/list` answers only the allowed tools; a `tools/call` of any other is
refused without reaching the server.

## Host registry and layered inheritance

`shed mcp` manages host-level MCP server definitions (`mcp.list`, `mcp.set`, `mcp.enable`, `mcp.remove`),
persisted in `mcp-servers.json` beside the state file:

```sh
shed secret set --scope shed/mcp SUPABASE_MCP_AUTH < token
shed mcp add supabase --type http --url https://mcp.supabase.com/mcp \
  --header Authorization=secret:SUPABASE_MCP_AUTH --tool list_tables --tool execute_sql
shed mcp ls
shed mcp disable supabase
shed mcp enable supabase
shed mcp rm supabase
```

Secrets referenced as `secret:NAME` default to the `shed/mcp` scope (overridable with `--scope`). Plain
values that look like raw credentials are refused so secrets never enter `mcp-servers.json`, and so is a URL with
`user:pass@` or a key-like query value and a stdio argument that looks like a key. An http or sse server's URL
must be `http://` or `https://` with no whitespace or control character, its header names HTTP tokens and its header
values free of control characters, so nothing it holds can add an option to the proxy's `curl` call; `mcp.list` and `sessions.ls`
return secret/env references by name, plain values, URL credentials and key-like arguments redacted to `***` (as
do a terminal's ACP session `mcp_servers`), and
(`mcp.list`) whether each referenced secret is saved.

Every `shed run --acp <agent>` resolves MCP servers across three layers unless `--no-default-mcp` is set:

1. **Host defaults** — enabled servers in the host MCP registry (`shed mcp ls`).
2. **Project layer** — `<repo>/.agents/tools.toml` and/or `.mcp.json` in `cwd`. A project entry can add servers,
   disable a host server (`enabled = false`), or narrow its `tools` allowlist (intersected with the parent;
   never widened, even when redefining a server by name). Entries in `tools.toml` with `roles` are skipped
   when no role is supplied. The project layer is untrusted unless the run passes `--trust-project`
   (`trust_project`): an untrusted project server that runs a command (stdio) or reads a `secret:` or `env:`
   key (or `${VAR}` in `.mcp.json`) refuses the run, its `keys` scope is ignored, and its CLIs are looked up on PATH only (no `min`
   or `probe`), so a checkout cannot send shed's keys to its own endpoint or run a command through
   an MCP server or `tools check`. Each project file is read only when it is a regular file of at most 1 MiB
(a link to one is followed). Trusted or not, a project URL with `user:pass@` or a key-like query value or a
   stdio argument that looks like a key refuses the run, as does a server listed twice in `tools.toml` or an
   http or sse endpoint the host registry would refuse (above). Disabling or
   narrowing an inherited server needs no trust.
3. **Per-run overrides** — `--tools <file>` (same override rules), `--mcp <file>` (overrides by name), or
   `--no-default-mcp` (skips layers 1 and 2 completely for hermetic runs).

Resumed sessions (`--resume`) keep their saved resolved server snapshot (including an empty set) automatically without re-passing `--tools`.
Health, usage, and model probes run with zero MCP servers loaded.

## Asking first

`shed tools check --agent <ID> [--cwd D] [--no-default-mcp | --trust-project] [file]` (`tools.check`) starts nothing: it
resolves the layered servers and CLIs (host defaults + project files in `--cwd` + optional `file`, or only
`file` with `--no-default-mcp`), reporting each server (`direct` or `proxy`) and each missing server or CLI
with why: the agent loads no servers, a stdio command or CLI not on PATH, a key with nothing behind it
(looked up by name, never read), or a CLI under its `min` (its `probe`, default `<name> --version`, runs for
at most 5 s). With nothing missing it also gives the agent's own config text, a proxied server as
`shed mcp proxy {terminal} <server>`. `run` checks the same, CLI floors aside, and refuses with the list. On
the `wire` it is `tools.check`, a `script: read` method, so a `shed script` may call it.
