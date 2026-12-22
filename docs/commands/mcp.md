`shed mcp ls|add|enable|disable|rm`

Host-level MCP server registry (persisted in `mcp-servers.json`, never storing raw secrets): `ls` lists saved servers with secret status (`ok`/`missing`); `add <NAME>` registers or updates a `stdio` (`-- <command> [args…]`, `--env K=V`), `http` or `sse` (`--type http|sse`, `--url U`, `--header K=V`) server with optional `--tool NAME…`, `--scope S` (default `shed/mcp`) and `--disabled`; `enable` / `disable` toggles default ACP injection; `rm` removes one (docs/acp/tools.md).
