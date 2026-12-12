# shed-tools

One list of MCP servers and CLIs for every agent shed runs: the `Tools` value a caller passes to shed's
`run` and `tools.check`, and the parser of a repo's `.agents/tools.toml` over its `.mcp.json`.

```rust
let listed = shed_tools::parse(&tools_toml, &mcp_json)?;
let tools = listed.for_role("impl");
```

A key is only ever named (`secret:NAME`, `env:NAME`), never a value: shed reads it when it starts the server.
