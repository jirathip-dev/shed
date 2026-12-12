use serde_json::{Value, json};

pub(crate) fn example() -> (Value, Value) {
    (
        json!({"terminal": "app-impl-4760", "server": "supabase-dev"}),
        json!({"name": "supabase-dev", "type": "http",
               "url": "https://mcp.supabase.com/mcp?project_ref=dev",
               "headers": {"Authorization": {"plain": "Bearer sbp_…"}}}),
    )
}
