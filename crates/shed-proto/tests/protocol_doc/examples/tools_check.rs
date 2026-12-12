use serde_json::{Value, json};

pub(crate) fn example() -> (Value, Value) {
    (
        json!({"agent": "antigravity-acp", "tools": {
            "keys": "drover/app",
            "servers": [{"name": "supabase-dev", "type": "http",
                         "url": "https://mcp.supabase.com/mcp?project_ref=dev",
                         "headers": {"Authorization": {"secret": "SUPABASE_MCP_AUTH"}}}],
            "clis": [{"name": "deno", "min": "2.0"}]}}),
        json!({"servers": [{"name": "supabase-dev", "via": "proxy"}],
               "missing": [{"kind": "cli", "name": "deno",
                            "why": {"code": "too_old", "found": "1.46.3", "min": "2.0"}}]}),
    )
}
