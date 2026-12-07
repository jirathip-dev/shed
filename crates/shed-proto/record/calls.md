type: Option<crate::Calls>
serde: skip_serializing_if = "Option::is_none"

how its tool calls read: the title of an MCP call (`mcp`, as `<before>{server}<between>{tool}`), whether a command is its title (`run_title`) and whether its calls name their subject reliably (`subjects`); see [Session setup](session-setup.md)
