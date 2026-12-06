use serde_json::{Value, json};

pub(crate) fn example() -> (Value, Value) {
    (
        json!({"from": "2026-12-01", "to": "2026-12-07", "account": "work"}),
        json!([{"day": "2026-12-01", "provider": "claude", "account": "work", "agent": "claude-acp",
                "tokens": {"input": 120_000, "cache_read": 900_000, "cache_write": 40_000, "output": 18_000},
                "cost": {"amount": 1.42, "currency": "USD"}}]),
    )
}
