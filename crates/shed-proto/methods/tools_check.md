wire: tools.check
params: CheckParams
result: CheckReply
script: read

Whether `agent` could start with `tools` on this host, starting nothing: each server it would get, directly or through `shed mcp proxy`, and each server or CLI it would lack.
A server is proxied when the agent does not take its transport (the record's `[capabilities]` `mcp_http` and `mcp_sse`, over which the agent's last ACP handshake wins; unknown is stdio only), when it lists `tools` or when it names a key. A key is looked up by name only, never read: `secret:NAME` in shed's store under the list's `keys` scope, `env:NAME` in the server's environment. Each CLI's probe runs (5 s).
