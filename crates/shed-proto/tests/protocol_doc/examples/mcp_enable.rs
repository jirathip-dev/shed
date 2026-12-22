use serde_json::{Value, json};

pub(crate) fn example() -> (Value, Value) {
    (
        json!({"name": "supabase", "enabled": false}),
        json!({
            "name": "supabase",
            "type": "http",
            "url": "https://mcp.supabase.com/mcp",
            "headers": {"Authorization": {"secret": "SUPABASE_MCP_AUTH"}},
            "enabled": false,
            "secrets": {"SUPABASE_MCP_AUTH": true}
        }),
    )
}
