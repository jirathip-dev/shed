wire: tools.check
params: CheckParams
result: CheckReply
script: read

Whether `agent` could start with the resolved `tools` on this host, starting nothing: each server it would get, directly or through `shed mcp proxy`, and each server or CLI it would lack.
Unless `no_default_mcp` is true, enabled host-level MCP servers (`mcp.list`) are merged with any project `<repo>/.agents/tools.toml` / `.mcp.json` found in `cwd`, then with `tools`. Unless `trust_project` is true, a project server that runs a command (stdio) or reads a secret or env key is refused and project CLIs are not probed.
A server is proxied when the agent does not take its transport (the record's `[capabilities]` `mcp_http` and `mcp_sse`, over which the agent's last ACP handshake wins; unknown is stdio only), when it lists `tools` or when it names a key. A key is looked up by name only, never read: `secret:NAME` in shed's store under the server's `keys` scope (defaulting to the list's `keys` scope, or `shed/mcp` for host servers), `env:NAME` in the server's environment. Each host, `tools` or trusted project CLI's probe runs (5 s).
