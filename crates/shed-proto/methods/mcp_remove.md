wire: mcp.remove
params: McpRemoveParams
script: guarded

Remove a host-level MCP server definition by name (idempotent).
Stored secrets under `shed/mcp` or another scope are not removed.
