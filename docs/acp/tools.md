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
refused without reaching the server. `proxy` is the only `action` under `shed mcp`.

## Asking first

`shed tools check --agent <ID> <file>` (`tools.check`) starts nothing: each server and whether it would be
direct or proxied, and each one missing with why: the agent loads no servers, a stdio command or CLI not on
PATH, a key with nothing behind it (looked up by name, never read), a CLI under its `min` (its `probe`,
default `<name> --version`, runs for at most 5 s). With nothing missing it also gives the agent's own config
text, a proxied server as `shed mcp proxy {terminal} <server>`. `run` checks the same, CLI floors aside, and
refuses with the list. On the `wire` it is `tools.check`, a `script: read` method, so a `shed script` may call it.
