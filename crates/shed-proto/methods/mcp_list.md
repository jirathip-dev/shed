wire: mcp.list
result: Vec<McpServerInfo>
script: read

Host-level MCP servers saved on this host, sorted by name.
Secret and environment references stay by name, plain values are redacted to `***`, and `secrets` reports whether each referenced `secret:NAME` exists in shed's secret store (never values).
