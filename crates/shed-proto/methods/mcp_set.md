wire: mcp.set
params: McpServerEntry
result: McpServerInfo
script: guarded

Add or replace a host-level MCP server definition (`stdio`, `http`, or `sse`), persisted in `mcp-servers.json`.
`secret:NAME` refs default to the `shed/mcp` secret scope unless `keys` is set. Plain values that look like raw credentials are refused so secrets never land in config; returns the saved server with plain values redacted.
