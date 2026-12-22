wire: mcp.enable
params: McpEnableParams
result: McpServerInfo
script: guarded

Enable or disable a host-level MCP server by name.
Disabled servers stay saved in `mcp-servers.json` but are not injected into ACP runs by default.
