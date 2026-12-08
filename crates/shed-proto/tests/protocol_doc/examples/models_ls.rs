use serde_json::{Value, json};

pub(crate) fn example() -> (Value, Value) {
    (
        json!({"agent": "claude-acp"}),
        json!([{"agent": "claude-acp", "account": "work",
                "models": [["default", "Default (recommended)"], ["sonnet", "Sonnet"]],
                "seen": 1_765_000_000_000_u64, "age_secs": 3_600}]),
    )
}
